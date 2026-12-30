//! No Linux: o editor, o terminal e a Lixeira do GNOME.

use std::{path::Path, process::Command};

use super::programas;
use crate::processos::novo_comando;

fn soltar(comando: &mut Command) {
    // Fora do grupo do Vitral: o programa continua aberto se o Vitral fechar.
    use std::os::unix::process::CommandExt;
    comando.process_group(0);
    for variavel in super::MARCAS_DO_CLAUDE {
        comando.env_remove(variavel);
    }
    if let Err(erro) = comando.spawn() {
        eprintln!("vitral: não abriu {:?}: {erro}", comando.get_program());
    }
}

/// Abre a pasta ou o arquivo no editor escolhido; com a linha, o arquivo já nela.
pub fn abrir_no_editor(pasta: &Path, linha: Option<u32>) {
    let editor = programas::editor();
    let programa = editor.achar().unwrap_or_else(|| "code".into());
    soltar(novo_comando(programa).args(editor.argumentos(pasta, linha)));
}

/// Só o Windows tem o PowerShell dos instaladores: aqui não é chamado, e abre o terminal comum.
#[allow(dead_code)]
pub fn abrir_powershell(pasta: &Path, comando: &str) {
    abrir_terminal(pasta, Some(comando));
}

/// Abre um terminal na pasta; com `comando`, roda ele e deixa o shell aberto depois.
pub fn abrir_terminal(pasta: &Path, comando: Option<&str>) {
    let Some(terminal) = programas::terminal() else {
        eprintln!("vitral: não achei um terminal neste computador");
        return;
    };
    let programa = terminal.achar().unwrap_or_else(|| terminal.id.into());
    // O xterm não tem opção de pasta: ele começa na do processo.
    soltar(novo_comando(programa).current_dir(pasta).args(terminal.argumentos(pasta, comando)));
}
