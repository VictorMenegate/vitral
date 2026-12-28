//! O registro das quedas: um pânico em qualquer thread vai para `queda.log`, na pasta dos dados,
//! com a versão, a thread, a mensagem e o rastro. Uma thread de fundo que cai não derruba o app,
//! mas sumia calada; a da janela derruba, e os chats que rodavam eram cortados sem pista. Na
//! abertura seguinte, o Vitral avisa que houve erro e diz onde está o registro.

use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::OnceLock,
};

static ARQUIVO: OnceLock<PathBuf> = OnceLock::new();
/// Os chats com turno rodando agora (o motor anota a cada mudança): vão na marca da queda da
/// janela, para a abertura seguinte retomar só eles.
static TURNOS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// O motor anota os chats com turno rodando (a cada turno que entra ou sai).
pub fn anotar_turnos<'a>(chats: impl Iterator<Item = &'a String>) {
    let mut turnos = TURNOS.lock().unwrap_or_else(|e| e.into_inner());
    turnos.clear();
    turnos.extend(chats.cloned());
}

/// Acima disto o registro troca de arquivo (o anterior vira `queda.log.1`).
const TAMANHO_MAXIMO: u64 = 1024 * 1024;

/// Liga o registro, mantendo o gancho que já existia (o que escreve no terminal).
pub fn instalar(pasta: &Path) {
    if ARQUIVO.set(pasta.join("queda.log")).is_err() {
        return;
    }
    let anterior = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        registrar(info);
        // O pânico da thread da janela derruba o app: os agentes saem e o que eles abriram fica
        // (ver `processos::soltar_na_queda`); a próxima abertura retoma os turnos cortados.
        if da_janela() {
            crate::processos::soltar_na_queda();
        }
        anterior(info);
    }));
}

/// A thread que caiu é a da janela (a `main`): a queda derruba o Vitral. A de uma thread de fundo
/// só a perde.
fn da_janela() -> bool {
    std::thread::current().name() == Some("main")
}

/// O que a abertura sabe da queda anterior: o aviso, se ela derrubou o Vitral (a thread da
/// janela) e os chats que rodavam nela.
pub struct QuedaAnterior {
    pub aviso: String,
    pub derrubou: bool,
    pub rodavam: Vec<String>,
}

fn registrar(info: &std::panic::PanicHookInfo) {
    let Some(arquivo) = ARQUIVO.get() else { return };
    let thread = std::thread::current();
    let mensagem = info
        .payload()
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(sem mensagem)".into());
    let texto = texto_da_queda(
        &chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        thread.name().unwrap_or("sem nome"),
        &mensagem,
        &info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default(),
        &rastro(),
    );
    if std::fs::metadata(arquivo).is_ok_and(|m| m.len() > TAMANHO_MAXIMO) {
        let _ = std::fs::rename(arquivo, arquivo.with_extension("log.1"));
    }
    if let Ok(mut saida) = std::fs::OpenOptions::new().create(true).append(true).open(arquivo) {
        let _ = saida.write_all(texto.as_bytes());
    }
    // A marca diz "janela" quando foi a da janela, com os chats que rodavam, um por linha; a de
    // uma thread de fundo não apaga isso. Sem esperar o cadeado: quem caiu pode estar com ele.
    if da_janela() {
        let rodavam = match TURNOS.try_lock() {
            Ok(turnos) => turnos.clone(),
            Err(std::sync::TryLockError::Poisoned(envenenado)) => envenenado.into_inner().clone(),
            Err(std::sync::TryLockError::WouldBlock) => Vec::new(),
        };
        let _ = std::fs::write(marca(arquivo), conteudo_da_marca(&rodavam));
    } else {
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(marca(arquivo));
    }
}

/// A primeira linha da marca quando a queda foi da thread da janela.
const DERRUBOU: &str = "janela";

fn conteudo_da_marca(rodavam: &[String]) -> String {
    std::iter::once(DERRUBOU).chain(rodavam.iter().map(String::as_str)).collect::<Vec<_>>().join("\n")
}

/// O rastro de agora, como vai no registro. O release do Windows confere com `vitral --rastro` que
/// ele sai com nomes (o `vitral::main`).
#[inline(never)]
pub fn rastro() -> String {
    std::backtrace::Backtrace::force_capture().to_string()
}

/// O rastro traz o nome de `rastro` num quadro ("0: vitral::queda::rastro", ou só "0: rastro" com
/// as linhas do perfil de desenvolvimento), e não só "<unknown>".
#[cfg(test)]
fn tem_o_nome_do_rastro(texto: &str) -> bool {
    texto.lines().any(|linha| linha.trim_start().split_once(": ").is_some_and(|(_, nome)| nome == "rastro" || nome.ends_with("::rastro")))
}

fn texto_da_queda(hora: &str, thread: &str, mensagem: &str, onde: &str, rastro: &str) -> String {
    format!("== {hora} · versão {} · thread {thread}\n{mensagem}\nem {onde}\n{rastro}\n\n", crate::atualizacao::VERSAO)
}

/// A marca de que houve queda desde a última abertura (o registro em si fica).
fn marca(arquivo: &Path) -> PathBuf {
    arquivo.with_extension("nova")
}

/// Na abertura: houve erro interno desde a anterior? Devolve o aviso, diz se ele derrubou o
/// Vitral, e apaga a marca.
pub fn aviso_da_anterior(pasta: &Path) -> Option<QuedaAnterior> {
    let arquivo = pasta.join("queda.log");
    let conteudo = std::fs::read_to_string(marca(&arquivo)).ok()?;
    let mut linhas = conteudo.lines().map(str::trim).filter(|l| !l.is_empty());
    let derrubou = linhas.next() == Some(DERRUBOU);
    let rodavam: Vec<String> = if derrubou { linhas.map(str::to_string).collect() } else { Vec::new() };
    std::fs::remove_file(marca(&arquivo)).ok()?;
    let aviso = if derrubou {
        format!(
            "O Vitral fechou por um erro interno. As conversas que ele cortou continuam sozinhas, e o que os agentes abriram ficou aberto. O registro ficou em {}.",
            arquivo.display()
        )
    } else {
        format!("O Vitral teve um erro interno desde a última abertura. O registro ficou em {}.", arquivo.display())
    };
    Some(QuedaAnterior { aviso, derrubou, rodavam })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_aviso_sai_uma_vez_so_com_a_marca() {
        let pasta = std::env::temp_dir().join(format!("vitral-queda-{}", crate::modelo::novo_id()));
        std::fs::create_dir_all(&pasta).unwrap();
        assert!(aviso_da_anterior(&pasta).is_none());
        // A de uma thread de fundo não derrubou o Vitral.
        std::fs::write(marca(&pasta.join("queda.log")), "").unwrap();
        let queda = aviso_da_anterior(&pasta).unwrap();
        assert!(queda.aviso.contains("queda.log") && !queda.derrubou, "{}", queda.aviso);
        assert!(aviso_da_anterior(&pasta).is_none());
        // A da janela, sim: os turnos que rodavam nela continuam.
        std::fs::write(marca(&pasta.join("queda.log")), conteudo_da_marca(&["c1".into(), "c2".into()])).unwrap();
        let queda = aviso_da_anterior(&pasta).unwrap();
        assert!(queda.derrubou && queda.aviso.contains("continuam sozinhas"), "{}", queda.aviso);
        assert_eq!(queda.rodavam, ["c1", "c2"]);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    // Só no perfil de desenvolvimento: o de release sai sem os símbolos (`strip`), e no Windows
    // quem confere é o release.yml, com o vitral.pdb ao lado do .exe.
    #[cfg(debug_assertions)]
    #[test]
    fn o_rastro_tem_o_nome_desta_funcao() {
        assert!(tem_o_nome_do_rastro(&rastro()), "{}", rastro());
        assert!(!tem_o_nome_do_rastro("   0: <unknown>\n   1: <unknown>\n"));
    }

    #[test]
    fn o_texto_traz_versao_thread_e_lugar() {
        let texto = texto_da_queda("2026-11-17 12:00:00", "main", "deu ruim", "src/motor.rs:10", "rastro");
        assert!(texto.contains("thread main") && texto.contains("deu ruim") && texto.contains("src/motor.rs:10"));
    }
}
