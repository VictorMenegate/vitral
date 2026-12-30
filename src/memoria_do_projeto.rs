//! A memória que o Claude Code guarda por projeto (a pasta `memory/`, com o `MEMORY.md` de índice):
//! onde ela mora, em que estado está e o pedido de arrumá-la.
//!
//! O porquê (pesquisa de 30/12/2026, no LEIA-ME): só o começo do índice entra numa conversa nova (200
//! linhas ou 25 KB), e o que passa disso some sem aviso; memória pequena e em dia rende mais que a
//! grande; e quem arruma nunca escreve por cima sem mostrar antes. Daí:
//!
//! - `Saude`: o tamanho do índice, as notas que ninguém aponta e os links que não levam a nada. Sai só
//!   dos arquivos, sem perguntar a modelo nenhum.
//! - `guardar_copia` e `pedido_de_arrumar`: a arrumação é uma conversa em Planejar, a pedido, com uma
//!   cópia da pasta guardada antes.
//! - `ponteiro`: os outros agentes não sabem dessa pasta; o prompt deles diz onde ela está.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
};

use serde_json::Value;

/// O índice, que o Claude Code põe em toda conversa nova.
pub const INDICE: &str = "MEMORY.md";

/// Até quanto do índice entra numa conversa (documentação do Claude Code, 30/12/2026).
pub const LINHAS_QUE_ENTRAM: usize = 200;
pub const BYTES_QUE_ENTRAM: usize = 25_000;

/// A partir de quanto do limite o índice está quase cheio.
const QUASE: f32 = 0.85;

/// Quantas cópias de antes da arrumação ficam guardadas por projeto.
const COPIAS: usize = 5;

/// A partir de quantos bytes de notas a arrumação vai por partes: ler tudo de uma vez encheria o
/// contexto da conversa antes de ela propor qualquer coisa.
const MEMORIA_GRANDE: usize = 200_000;

/// Quantas notas uma arrumação por partes abre.
const NOTAS_POR_VEZ: usize = 40;

/// A pasta da memória de quem trabalha em `cwd`, se já há uma: a do `autoMemoryDirectory` de quem usa,
/// ou a do projeto na pasta do Claude Code (`config`). Subpasta e worktree dividem a do repositório.
pub fn pasta(config: &Path, cwd: &Path, casa: Option<&Path>) -> Option<PathBuf> {
    let raiz = raiz_do_projeto(cwd);
    let escolhida = [raiz.join(".claude/settings.local.json"), config.join("settings.json")]
        .iter()
        .find_map(|arquivo| pasta_escolhida(arquivo, casa));
    let pasta = escolhida.unwrap_or_else(|| config.join("projects").join(crate::claude::nome_do_projeto(&raiz.to_string_lossy())).join("memory"));
    pasta.join(INDICE).is_file().then_some(pasta)
}

/// O `autoMemoryDirectory` de um arquivo de configuração do Claude Code.
fn pasta_escolhida(arquivo: &Path, casa: Option<&Path>) -> Option<PathBuf> {
    let configuracao: Value = serde_json::from_slice(&std::fs::read(arquivo).ok()?).ok()?;
    let pasta = configuracao["autoMemoryDirectory"].as_str()?.trim();
    match (pasta.strip_prefix("~/"), casa) {
        (Some(resto), Some(casa)) => Some(casa.join(resto)),
        _ => Some(PathBuf::from(pasta)).filter(|p| p.is_absolute()),
    }
}

/// A raiz do repositório de `cwd` (a do principal, num worktree), ou a própria pasta fora de um.
fn raiz_do_projeto(cwd: &Path) -> PathBuf {
    let Some(raiz) = cwd.ancestors().find(|p| p.join(".git").exists()) else {
        return cwd.to_path_buf();
    };
    // Num worktree, o `.git` é um arquivo que aponta para dentro do repositório principal.
    std::fs::read_to_string(raiz.join(".git"))
        .ok()
        .and_then(|t| t.trim().strip_prefix("gitdir:").map(|d| PathBuf::from(d.trim())))
        .and_then(|d| d.ancestors().find(|p| p.file_name().is_some_and(|n| n == ".git")).and_then(Path::parent).map(Path::to_path_buf))
        .unwrap_or_else(|| raiz.to_path_buf())
}

/// O estado da memória de um projeto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saude {
    pub linhas: usize,
    pub bytes: usize,
    pub notas: usize,
    pub bytes_das_notas: usize,
    /// As notas a que nem o índice nem outra nota leva.
    pub fora_do_indice: Vec<String>,
    /// Os links para nota que não existe.
    pub quebrados: Vec<String>,
}

impl Saude {
    /// Lê a pasta. `None` sem índice.
    pub fn medir(pasta: &Path) -> Option<Self> {
        let indice = std::fs::read_to_string(pasta.join(INDICE)).ok()?;
        let mut notas: HashMap<String, String> = HashMap::new();
        for entrada in std::fs::read_dir(pasta).ok()?.flatten() {
            let nome = entrada.file_name().to_string_lossy().to_string();
            if nome.ends_with(".md") && nome != INDICE && entrada.path().is_file() {
                notas.insert(nome, std::fs::read_to_string(entrada.path()).unwrap_or_default());
            }
        }
        Some(Self::das_notas(&indice, &notas))
    }

    fn das_notas(indice: &str, notas: &HashMap<String, String>) -> Self {
        // Cada nota atende pelo arquivo e pelo `name:` dela.
        let mut por_nome: HashMap<&str, &str> = HashMap::new();
        for (arquivo, texto) in notas {
            por_nome.insert(arquivo.trim_end_matches(".md"), arquivo);
            if let Some(nome) = nome_da_nota(texto) {
                por_nome.entry(nome).or_insert(arquivo);
            }
        }
        let mut quebrados: BTreeSet<String> = BTreeSet::new();
        let mut vistas: HashSet<&str> = HashSet::new();
        let mut a_ler: Vec<&str> = vec![indice];
        while let Some(texto) = a_ler.pop() {
            let (arquivos, nomes) = links(texto);
            for arquivo in arquivos {
                match notas.get_key_value(&arquivo) {
                    Some((nota, texto)) => {
                        if vistas.insert(nota) {
                            a_ler.push(texto);
                        }
                    }
                    None => {
                        quebrados.insert(arquivo);
                    }
                }
            }
            // O `[[nome]]` que ainda não existe marca o que vale escrever um dia: não é erro.
            for arquivo in nomes.iter().filter_map(|n| por_nome.get(n.as_str())) {
                if let Some((nota, texto)) = notas.get_key_value(*arquivo)
                    && vistas.insert(nota)
                {
                    a_ler.push(texto);
                }
            }
        }
        let mut fora_do_indice: Vec<String> = notas.keys().filter(|n| !vistas.contains(n.as_str())).cloned().collect();
        fora_do_indice.sort();
        Self {
            linhas: indice.lines().count(),
            bytes: indice.len(),
            notas: notas.len(),
            bytes_das_notas: notas.values().map(String::len).sum(),
            fora_do_indice,
            quebrados: quebrados.into_iter().collect(),
        }
    }

    /// Quanto do que entra numa conversa o índice já ocupa (1 é o limite).
    pub fn cheio(&self) -> f32 {
        (self.linhas as f32 / LINHAS_QUE_ENTRAM as f32).max(self.bytes as f32 / BYTES_QUE_ENTRAM as f32)
    }

    pub fn passou(&self) -> bool {
        self.cheio() > 1.0
    }

    pub fn quase_cheio(&self) -> bool {
        self.cheio() >= QUASE
    }

    /// Há o que arrumar.
    pub fn pede_arrumacao(&self) -> bool {
        self.quase_cheio() || !self.fora_do_indice.is_empty() || !self.quebrados.is_empty()
    }

    /// O tamanho do índice no que estiver mais perto do limite: o usado, o limite e se a conta é em
    /// linhas (senão, em KB).
    pub fn ocupado(&self) -> (usize, usize, bool) {
        if self.linhas as f32 / LINHAS_QUE_ENTRAM as f32 >= self.bytes as f32 / BYTES_QUE_ENTRAM as f32 {
            return (self.linhas, LINHAS_QUE_ENTRAM, true);
        }
        // Para cima só quando passou: "25 de 25 KB" não diria que falta espaço.
        let kb = if self.passou() { self.bytes.div_ceil(1000) } else { self.bytes / 1000 };
        (kb, BYTES_QUE_ENTRAM / 1000, false)
    }

    /// O que ler antes do plano: a memória pequena, inteira; a grande, por partes.
    fn leitura(&self) -> String {
        if self.bytes_das_notas <= MEMORIA_GRANDE {
            return "Leia o índice e as notas".into();
        }
        format!(
            "São {} notas e {} KB: não abra todas, que não cabem numa conversa. Leia o índice e, das notas, só as que a medição apontou, as \
             que o índice mostra repetidas ou vencidas e as que for mudar, até {NOTAS_POR_VEZ} nesta vez; diga no plano o que ficou para outra. \
             Então pare",
            self.notas,
            self.bytes_das_notas / 1000
        )
    }

    /// Os achados, para o pedido ao agente.
    fn para_o_agente(&self) -> String {
        let mut linhas = vec![format!(
            "{} notas; o índice tem {} linhas e {} bytes (só as primeiras {LINHAS_QUE_ENTRAM} linhas ou {BYTES_QUE_ENTRAM} bytes entram numa \
             conversa nova).",
            self.notas, self.linhas, self.bytes
        )];
        let lista = |nomes: &[String]| {
            let mais = nomes.len().saturating_sub(30);
            let primeiros = nomes.iter().take(30).cloned().collect::<Vec<_>>().join(", ");
            if mais > 0 { format!("{primeiros} e mais {mais}") } else { primeiros }
        };
        if !self.fora_do_indice.is_empty() {
            linhas.push(format!("Notas a que nada leva: {}.", lista(&self.fora_do_indice)));
        }
        if !self.quebrados.is_empty() {
            linhas.push(format!("Links para nota que não existe: {}.", lista(&self.quebrados)));
        }
        linhas.join("\n")
    }
}

/// O `name:` do cabeçalho de uma nota.
fn nome_da_nota(texto: &str) -> Option<&str> {
    let cabecalho = texto.strip_prefix("---")?.split("\n---").next()?;
    cabecalho.lines().find_map(|l| l.strip_prefix("name:")).map(|n| n.trim().trim_matches(['"', '\''])).filter(|n| !n.is_empty())
}

/// O que um texto liga: os arquivos dos `](nota.md)` e os nomes dos `[[nota]]`.
fn links(texto: &str) -> (Vec<String>, Vec<String>) {
    let mut arquivos = Vec::new();
    for pedaco in texto.split("](").skip(1) {
        let Some((alvo, _)) = pedaco.split_once(')') else { continue };
        let alvo = alvo.split('#').next().unwrap_or_default().trim().trim_start_matches("./");
        // Só as notas da própria pasta: um caminho ou um endereço é de fora.
        if alvo.ends_with(".md") && !alvo.contains('/') && alvo != INDICE {
            arquivos.push(alvo.to_string());
        }
    }
    let nomes = texto
        .split("[[")
        .skip(1)
        .filter_map(|p| p.split_once("]]"))
        .map(|(nome, _)| nome.split('|').next().unwrap_or_default().trim().trim_end_matches(".md").to_string())
        .filter(|n| !n.is_empty() && !n.contains('\n'))
        .collect();
    (arquivos, nomes)
}

/// Copia a pasta da memória para `destino/<projeto>-<momento>` e deixa só as últimas cópias dela.
pub fn guardar_copia(pasta: &Path, destino: &Path, agora: u64) -> std::io::Result<PathBuf> {
    // "…/projects/-home-ana-loja/memory": quem diz de que projeto é a pasta de cima.
    let projeto = pasta.parent().and_then(Path::file_name).map(|n| n.to_string_lossy().trim_matches('-').to_string()).unwrap_or_default();
    let projeto = if projeto.is_empty() { "memoria".to_string() } else { projeto };
    let momento = crate::modelo::no_fuso_local(agora as i64).format("%Y%m%d-%H%M%S");
    let copia = destino.join(format!("{projeto}-{momento}"));
    std::fs::create_dir_all(&copia)?;
    for entrada in std::fs::read_dir(pasta)?.flatten() {
        if entrada.path().is_file() {
            std::fs::copy(entrada.path(), copia.join(entrada.file_name()))?;
        }
    }
    let mut antigas: Vec<PathBuf> = std::fs::read_dir(destino)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.file_name().is_some_and(|n| e_copia_de(&n.to_string_lossy(), &projeto)))
        .collect();
    antigas.sort();
    let sobra = antigas.len().saturating_sub(COPIAS);
    for velha in antigas.into_iter().take(sobra) {
        let _ = std::fs::remove_dir_all(velha);
    }
    Ok(copia)
}

/// "<projeto>-AAAAMMDD-HHMMSS": a cópia é deste projeto, e não de um de nome parecido.
fn e_copia_de(nome: &str, projeto: &str) -> bool {
    nome.strip_prefix(projeto).and_then(|r| r.strip_prefix('-')).is_some_and(|m| {
        m.len() == 15 && m.bytes().enumerate().all(|(i, b)| if i == 8 { b == b'-' } else { b.is_ascii_digit() })
    })
}

/// O que aparece na conversa da arrumação.
pub const PEDIDO_DE_ARRUMAR: &str = "Arrumar a memória deste projeto: juntar o repetido, corrigir o que venceu e enxugar o índice.";

/// O que vai só ao agente. A conversa roda em Planejar: ele mostra o que faria, e só mexe com o seu
/// sim.
pub fn pedido_de_arrumar(pasta: &Path, copia: &Path, saude: &Saude) -> String {
    format!(
        "\
A memória está em {pasta}, com o índice em {INDICE}. {achados}
Uma cópia de agora ficou em {copia}: não mexa nela.

{leitura} e apresente um plano antes de mexer em qualquer arquivo:
1. Juntar as notas que dizem a mesma coisa, na mais completa.
2. Corrigir ou tirar o que venceu. Confira no código, no git ou no disco antes de dizer que venceu; sem como conferir, a nota fica.
3. Tirar o que o código e o git já dizem, e o que só valia para uma conversa.
4. Em cada nota que fica: a regra, o porquê e como se sabe que é verdade (o que conferiu e quando, ou \"só dito\").
5. O índice com uma linha por nota, de até 150 letras, por assunto. Assunto grande vira um índice à parte, com uma linha no principal. \
O alvo é ficar abaixo de 150 linhas e 18 KB.
Decisão do usuário e lugar de credencial nunca saem. No plano, diga nota por nota o que junta, corrige ou tira, e por quê. Aprovado, \
faça, e no fim confira que todo link do índice leva a uma nota que existe.",
        pasta = pasta.display(),
        copia = copia.display(),
        achados = saude.para_o_agente(),
        leitura = saude.leitura(),
    )
}

/// O que o prompt dos outros agentes diz: o Claude Code já lê a memória sozinho.
pub fn ponteiro(pasta: &Path) -> String {
    format!(
        "Memória do projeto: {}/{INDICE} é o índice do que já se aprendeu aqui, em notas que os agentes escreveram. Leia o índice antes de \
         começar e abra só as notas do assunto. Cada nota é da data em que foi escrita: confira antes de tratar como verdade.",
        pasta.display()
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    fn nova_pasta(nome: &str) -> PathBuf {
        let pasta = std::env::temp_dir().join(format!("vitral-memoria-{nome}-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&pasta).unwrap();
        pasta
    }

    fn escrever(arquivo: PathBuf, texto: &str) {
        std::fs::create_dir_all(arquivo.parent().unwrap()).unwrap();
        std::fs::write(arquivo, texto).unwrap();
    }

    #[test]
    fn a_memoria_e_a_do_repositorio_e_o_worktree_divide() {
        let base = nova_pasta("onde");
        let (config, repo, copia) = (base.join("claude"), base.join("loja"), base.join("wt/x"));
        std::fs::create_dir_all(repo.join(".git/worktrees/x")).unwrap();
        std::fs::create_dir_all(repo.join("src")).unwrap();
        escrever(copia.join(".git"), &format!("gitdir: {}\n", repo.join(".git/worktrees/x").display()));
        assert_eq!(pasta(&config, &repo, None), None, "sem índice, não há memória");
        let memoria = config.join("projects").join(crate::claude::nome_do_projeto(&repo.to_string_lossy())).join("memory");
        escrever(memoria.join(INDICE), "- [A](a.md)");
        for cwd in [repo.clone(), repo.join("src"), copia] {
            assert_eq!(pasta(&config, &cwd, None), Some(memoria.clone()), "{}", cwd.display());
        }
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_pasta_escolhida_nas_configuracoes_vale_para_todos() {
        let base = nova_pasta("escolhida");
        let (config, casa) = (base.join("claude"), base.join("casa"));
        escrever(config.join("settings.json"), r#"{"autoMemoryDirectory":"~/uma/memory"}"#);
        escrever(casa.join("uma/memory").join(INDICE), "x");
        assert_eq!(pasta(&config, &base.join("qualquer"), Some(&casa)), Some(casa.join("uma/memory")));
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn acha_a_nota_solta_e_o_link_quebrado() {
        let nota = |t: &str| t.to_string();
        let notas = HashMap::from([
            ("a.md".to_string(), nota("---\nname: nota-a\n---\nver [[nota-c]] e [[um-dia]]")),
            ("sub.md".to_string(), nota("- [B](b.md)\n- [Fora](https://x.com/y.md)")),
            ("b.md".to_string(), nota("b")),
            ("c.md".to_string(), nota("---\nname: \"nota-c\"\n---\nc")),
            ("solta.md".to_string(), nota("---\nname: solta\n---")),
        ]);
        let s = Saude::das_notas("# Índice\n- [A](a.md) · [Sumiu](sumiu.md)\n- [Sub](./sub.md#parte)", &notas);
        assert_eq!((s.linhas, s.notas, s.bytes_das_notas), (3, 5, notas.values().map(String::len).sum()));
        assert_eq!(s.fora_do_indice, ["solta.md"]);
        assert_eq!(s.quebrados, ["sumiu.md"], "o [[um-dia]] não é erro, e o endereço é de fora");
        assert!(s.pede_arrumacao() && !s.quase_cheio());
    }

    #[test]
    fn diz_quando_o_indice_esta_perto_do_limite() {
        let com = |linhas, bytes| Saude { linhas, bytes, ..Saude::default() };
        assert!(!com(100, 10_000).pede_arrumacao());
        assert!(com(160, 22_184).quase_cheio(), "88% dos 25 KB");
        assert_eq!(com(160, 22_184).ocupado(), (22, 25, false));
        assert_eq!(com(190, 9_000).ocupado(), (190, 200, true));
        assert_eq!(com(160, 25_100).ocupado(), (26, 25, false), "passou: arredonda para cima");
        assert!(com(201, 0).passou() && !com(200, 0).passou());
    }

    #[test]
    fn a_copia_de_antes_fica_e_as_velhas_saem() {
        let base = nova_pasta("copia");
        let (memoria, destino) = (base.join("projects/-home-ana-loja/memory"), base.join("copias"));
        escrever(memoria.join(INDICE), "indice");
        escrever(memoria.join("a.md"), "nota");
        // De outro projeto, com o começo igual: não conta nem sai.
        std::fs::create_dir_all(destino.join("home-ana-loja-nova-20260101-000000")).unwrap();
        for i in 0..COPIAS as u64 + 2 {
            let copia = guardar_copia(&memoria, &destino, 1_800_000_000 + i * 60).unwrap();
            assert_eq!(std::fs::read_to_string(copia.join("a.md")).unwrap(), "nota");
        }
        let copias: Vec<String> = std::fs::read_dir(&destino).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert_eq!(copias.iter().filter(|n| e_copia_de(n, "home-ana-loja")).count(), COPIAS);
        assert!(copias.iter().any(|n| n.starts_with("home-ana-loja-nova-")));
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn o_pedido_leva_os_achados_e_a_copia() {
        let saude = Saude { linhas: 160, bytes: 22_184, notas: 40, fora_do_indice: vec!["solta.md".into()], ..Saude::default() };
        let pedido = pedido_de_arrumar(Path::new("/m/memory"), Path::new("/c/copia"), &saude);
        assert!(pedido.contains("/m/memory") && pedido.contains("/c/copia") && pedido.contains("solta.md"), "{pedido}");
        assert!(pedido.contains("40 notas") && !pedido.contains("Links para nota que não existe"), "{pedido}");
        assert!(pedido.contains("Leia o índice e as notas e apresente um plano"), "{pedido}");
        assert!(ponteiro(Path::new("/m/memory")).contains("/m/memory/MEMORY.md"));
    }

    #[test]
    fn a_memoria_grande_e_arrumada_por_partes() {
        let saude = Saude { notas: 356, bytes_das_notas: 2_300_000, ..Saude::default() };
        let pedido = pedido_de_arrumar(Path::new("/m/memory"), Path::new("/c/copia"), &saude);
        assert!(pedido.contains("356 notas e 2300 KB: não abra todas") && pedido.contains("até 40 nesta vez"), "{pedido}");
        assert!(pedido.contains("Então pare e apresente um plano"), "{pedido}");
    }
}
