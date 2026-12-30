//! Os editores de código e os terminais que o Vitral sabe abrir, e os escolhidos em Configurações ›
//! Geral. Sem escolha (ou com o escolhido fora do computador), vale o primeiro instalado, na ordem
//! das listas: o VS Code e, no Linux, o terminal do GNOME. Antes eram só esses dois, e em quem não
//! os tinha o clique não fazia nada.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{PoisonError, RwLock},
};

/// Como o editor recebe a linha em que o arquivo abre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Linha {
    /// `--goto a.rs:12` (o VS Code e os que nasceram dele).
    Goto,
    /// `a.rs:12`.
    Junto,
    /// Não recebe: o arquivo abre no começo.
    Nenhuma,
}

pub struct Editor {
    /// O que vai à configuração.
    pub id: &'static str,
    pub nome: &'static str,
    /// Os nomes do programa no Linux.
    #[cfg_attr(windows, allow(dead_code))]
    comandos: &'static [&'static str],
    /// Onde o instalador do Windows o põe: a variável da pasta e o caminho dentro dela.
    #[cfg_attr(not(windows), allow(dead_code))]
    no_windows: &'static [(&'static str, &'static str)],
    linha: Linha,
}

pub const EDITORES: [Editor; 9] = [
    Editor {
        id: "code",
        nome: "VS Code",
        comandos: &["code"],
        no_windows: &[("LOCALAPPDATA", r"Programs\Microsoft VS Code\Code.exe"), ("ProgramFiles", r"Microsoft VS Code\Code.exe")],
        linha: Linha::Goto,
    },
    Editor {
        id: "cursor",
        nome: "Cursor",
        comandos: &["cursor"],
        no_windows: &[("LOCALAPPDATA", r"Programs\cursor\Cursor.exe"), ("ProgramFiles", r"cursor\Cursor.exe")],
        linha: Linha::Goto,
    },
    Editor {
        id: "windsurf",
        nome: "Windsurf",
        comandos: &["windsurf"],
        no_windows: &[("LOCALAPPDATA", r"Programs\Windsurf\Windsurf.exe")],
        linha: Linha::Goto,
    },
    // No PATH o `zed` pode ser o serviço do ZFS: os pacotes do editor usam `zeditor` por isso.
    Editor { id: "zed", nome: "Zed", comandos: &["zeditor"], no_windows: &[("LOCALAPPDATA", r"Programs\Zed\Zed.exe")], linha: Linha::Junto },
    Editor {
        id: "codium",
        nome: "VSCodium",
        comandos: &["codium", "vscodium"],
        no_windows: &[("LOCALAPPDATA", r"Programs\VSCodium\VSCodium.exe"), ("ProgramFiles", r"VSCodium\VSCodium.exe")],
        linha: Linha::Goto,
    },
    Editor {
        id: "code-insiders",
        nome: "VS Code Insiders",
        comandos: &["code-insiders"],
        no_windows: &[("LOCALAPPDATA", r"Programs\Microsoft VS Code Insiders\Code - Insiders.exe")],
        linha: Linha::Goto,
    },
    Editor { id: "subl", nome: "Sublime Text", comandos: &["subl"], no_windows: &[("ProgramFiles", r"Sublime Text\subl.exe")], linha: Linha::Junto },
    Editor { id: "gnome-text-editor", nome: "Text Editor", comandos: &["gnome-text-editor"], no_windows: &[], linha: Linha::Nenhuma },
    Editor { id: "kate", nome: "Kate", comandos: &["kate"], no_windows: &[("ProgramFiles", r"Kate\bin\kate.exe")], linha: Linha::Nenhuma },
];

/// As pastas dos programas de um usuário do Linux que nem sempre estão no PATH de um app aberto
/// pelo menu.
#[cfg(not(windows))]
fn pastas_conhecidas() -> Vec<PathBuf> {
    let do_usuario = dirs::home_dir().map(|casa| casa.join(".local/bin"));
    do_usuario.into_iter().chain(["/usr/bin", "/usr/local/bin", "/snap/bin"].map(PathBuf::from)).collect()
}

impl Editor {
    /// O programa instalado, ou `None`.
    pub fn achar(&self) -> Option<PathBuf> {
        #[cfg(windows)]
        {
            self.no_windows.iter().filter_map(|(variavel, dentro)| Some(PathBuf::from(std::env::var_os(variavel)?).join(dentro))).find(|p| p.is_file())
        }
        #[cfg(not(windows))]
        {
            let achado = super::achar_programa(std::env::var_os("PATH").as_deref(), self.comandos, &pastas_conhecidas());
            // O instalador do Zed põe o `zed` dele aqui, e o serviço do ZFS nunca mora nela.
            achado.or_else(|| dirs::home_dir().map(|casa| casa.join(".local/bin/zed")).filter(|z| self.id == "zed" && z.is_file()))
        }
    }

    pub fn argumentos(&self, caminho: &Path, linha: Option<u32>) -> Vec<OsString> {
        match (self.linha, linha.filter(|l| *l > 0)) {
            (Linha::Goto, linha) => super::argumentos_do_editor(caminho, linha),
            (Linha::Junto, Some(linha)) => {
                let mut alvo = caminho.as_os_str().to_os_string();
                alvo.push(format!(":{linha}"));
                vec![alvo]
            }
            _ => vec![caminho.as_os_str().to_os_string()],
        }
    }
}

/// Um terminal do Linux: o que ele recebe para abrir numa pasta e o que vai antes do comando.
#[cfg(not(windows))]
pub struct Terminal {
    pub id: &'static str,
    pub nome: &'static str,
    /// Os argumentos que abrem na pasta: `{}` é ela.
    pasta: &'static [&'static str],
    /// O que separa os argumentos dele do comando que ele roda.
    comando: &'static [&'static str],
}

#[cfg(not(windows))]
pub const TERMINAIS: [Terminal; 11] = [
    Terminal { id: "ptyxis", nome: "Ptyxis", pasta: &["--new-window", "--working-directory", "{}"], comando: &["--"] },
    Terminal { id: "gnome-terminal", nome: "GNOME Terminal", pasta: &["--working-directory={}"], comando: &["--"] },
    Terminal { id: "kgx", nome: "Console", pasta: &["--working-directory={}"], comando: &["--"] },
    Terminal { id: "konsole", nome: "Konsole", pasta: &["--workdir", "{}"], comando: &["-e"] },
    Terminal { id: "xfce4-terminal", nome: "Xfce Terminal", pasta: &["--working-directory={}"], comando: &["-x"] },
    Terminal { id: "ghostty", nome: "Ghostty", pasta: &["--working-directory={}"], comando: &["-e"] },
    Terminal { id: "kitty", nome: "kitty", pasta: &["--directory", "{}"], comando: &[] },
    Terminal { id: "alacritty", nome: "Alacritty", pasta: &["--working-directory", "{}"], comando: &["-e"] },
    Terminal { id: "wezterm", nome: "WezTerm", pasta: &["start", "--cwd", "{}"], comando: &["start", "--"] },
    Terminal { id: "foot", nome: "foot", pasta: &["--working-directory={}"], comando: &[] },
    Terminal { id: "xterm", nome: "xterm", pasta: &[], comando: &["-e"] },
];

#[cfg(not(windows))]
impl Terminal {
    pub fn achar(&self) -> Option<PathBuf> {
        super::achar_programa(std::env::var_os("PATH").as_deref(), &[self.id], &pastas_conhecidas())
    }

    /// Os argumentos para abrir na pasta e, com `comando`, rodá-lo e deixar o shell aberto depois.
    pub fn argumentos(&self, pasta: &Path, comando: Option<&str>) -> Vec<String> {
        let pasta = pasta.display().to_string();
        match comando {
            // O `cd` vai no comando: vale igual em todos, com ou sem a opção da pasta.
            Some(comando) => {
                let pasta = pasta.replace('\'', "'\\''");
                let linha = format!("cd '{pasta}' && {comando}; exec bash");
                self.comando.iter().map(|a| a.to_string()).chain(["bash".into(), "-lc".into(), linha]).collect()
            }
            None => self.pasta.iter().map(|a| a.replace("{}", &pasta)).collect(),
        }
    }
}

/// O que as Configurações escolheram; o editor já resolvido fica guardado (o nome dele vai nos
/// botões, que se desenham a toda hora, e procurar lê o disco).
struct Escolhidos {
    editor: String,
    terminal: String,
    resolvido: Option<&'static Editor>,
}

static ESCOLHIDOS: RwLock<Escolhidos> = RwLock::new(Escolhidos { editor: String::new(), terminal: String::new(), resolvido: None });

/// O editor e o terminal da configuração (vazio: o primeiro instalado).
pub fn usar(editor: &str, terminal: &str) {
    let iguais = {
        let atual = ESCOLHIDOS.read().unwrap_or_else(PoisonError::into_inner);
        atual.editor == editor && atual.terminal == terminal
    };
    if !iguais {
        *ESCOLHIDOS.write().unwrap_or_else(PoisonError::into_inner) = Escolhidos { editor: editor.into(), terminal: terminal.into(), resolvido: None };
    }
}

/// O item `id` da lista, se está instalado; senão o primeiro instalado.
fn escolher<T>(lista: &'static [T], e_este: impl Fn(&T) -> bool, instalado: impl Fn(&T) -> bool) -> Option<&'static T> {
    lista.iter().find(|p| e_este(p) && instalado(p)).or_else(|| lista.iter().find(|p| instalado(p)))
}

/// O editor que o "Abrir no…" abre agora. Sem nenhum instalado, o VS Code.
pub fn editor() -> &'static Editor {
    let (id, resolvido) = {
        let atual = ESCOLHIDOS.read().unwrap_or_else(PoisonError::into_inner);
        (atual.editor.clone(), atual.resolvido)
    };
    if let Some(editor) = resolvido {
        return editor;
    }
    let editor = escolher(&EDITORES, |e| e.id == id, |e| e.achar().is_some()).unwrap_or(&EDITORES[0]);
    let mut atual = ESCOLHIDOS.write().unwrap_or_else(PoisonError::into_inner);
    // Trocado enquanto procurava: a próxima chamada resolve o novo.
    if atual.editor == id {
        atual.resolvido = Some(editor);
    }
    editor
}

/// Os instalados, para o menu das Configurações.
pub fn editores_instalados() -> Vec<&'static Editor> {
    EDITORES.iter().filter(|e| e.achar().is_some()).collect()
}

/// O terminal dos logins e das instalações, ou `None` sem nenhum conhecido.
#[cfg(not(windows))]
pub fn terminal() -> Option<&'static Terminal> {
    let id = ESCOLHIDOS.read().unwrap_or_else(PoisonError::into_inner).terminal.clone();
    escolher(&TERMINAIS, |t| t.id == id, |t| t.achar().is_some())
}

/// Os terminais instalados (id e nome), para o menu das Configurações. No Windows não há escolha: é
/// o console do sistema.
pub fn terminais_instalados() -> Vec<(&'static str, &'static str)> {
    #[cfg(windows)]
    {
        Vec::new()
    }
    #[cfg(not(windows))]
    {
        TERMINAIS.iter().filter(|t| t.achar().is_some()).map(|t| (t.id, t.nome)).collect()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn editor_de(id: &str) -> &'static Editor {
        EDITORES.iter().find(|e| e.id == id).unwrap()
    }

    #[test]
    fn cada_editor_recebe_a_linha_do_jeito_dele() {
        let a = Path::new("/p/minha loja/a.rs");
        assert_eq!(editor_de("cursor").argumentos(a, Some(12)), ["--goto", "/p/minha loja/a.rs:12"]);
        assert_eq!(editor_de("zed").argumentos(a, Some(12)), ["/p/minha loja/a.rs:12"]);
        assert_eq!(editor_de("gnome-text-editor").argumentos(a, Some(12)), ["/p/minha loja/a.rs"]);
        // Sem linha, e com a linha 0, só o caminho.
        for e in &EDITORES {
            assert_eq!(e.argumentos(a, None), ["/p/minha loja/a.rs"], "{}", e.id);
            assert_eq!(e.argumentos(a, Some(0)), ["/p/minha loja/a.rs"], "{}", e.id);
        }
    }

    #[test]
    fn os_ids_nao_se_repetem_e_o_vs_code_e_o_primeiro() {
        assert_eq!(EDITORES[0].id, "code");
        let mut ids: Vec<&str> = EDITORES.iter().map(|e| e.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), EDITORES.len());
    }

    #[test]
    fn sem_o_escolhido_vale_o_primeiro_instalado() {
        let com = |id: &'static str, instalados: &'static [&'static str]| {
            escolher(&EDITORES, |e| e.id == id, |e| instalados.contains(&e.id)).map(|e| e.id)
        };
        assert_eq!(com("zed", &["code", "zed"]), Some("zed"));
        assert_eq!(com("", &["cursor", "zed"]), Some("cursor"));
        // O escolhido saiu do computador.
        assert_eq!(com("subl", &["code"]), Some("code"));
        assert_eq!(com("subl", &[]), None);
    }

    #[cfg(not(windows))]
    #[test]
    fn cada_terminal_abre_na_pasta_e_roda_o_comando() {
        let de = |id: &str| TERMINAIS.iter().find(|t| t.id == id).unwrap();
        let pasta = Path::new("/p/d'agua");
        // O Ptyxis continua recebendo o que sempre recebeu.
        assert_eq!(de("ptyxis").argumentos(pasta, None), ["--new-window", "--working-directory", "/p/d'agua"]);
        assert_eq!(de("ptyxis").argumentos(pasta, Some("codex login")), ["--", "bash", "-lc", "cd '/p/d'\\''agua' && codex login; exec bash"]);
        assert_eq!(de("gnome-terminal").argumentos(pasta, None), ["--working-directory=/p/d'agua"]);
        assert_eq!(de("kitty").argumentos(pasta, Some("ls"))[..2], ["bash", "-lc"]);
        assert_eq!(de("wezterm").argumentos(pasta, Some("ls"))[..3], ["start", "--", "bash"]);
        for t in &TERMINAIS {
            let args = t.argumentos(pasta, Some("ls"));
            assert_eq!(args.last().unwrap(), "cd '/p/d'\\''agua' && ls; exec bash", "{}", t.id);
        }
    }
}
