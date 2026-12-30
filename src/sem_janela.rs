//! O Vitral com a janela fechada. Com o celular ligado (`crate::celular`), ou com "Seguir com a
//! janela fechada" (Configurações › Geral), fechar a janela não encerra o app: as conversas seguem e
//! o celular continua achando este computador. Abrir o Vitral de novo (pelo menu, pelo clique num
//! aviso) traz a janela como estava.
//!
//! O que encerra: o botão do aviso que sai ao fechar, `vitral --encerrar`, ou a opção desligada em
//! Configurações › Celular (aí fechar volta a encerrar).
//!
//! `vitral --fundo` já começa sem janela. É o que o computador roda ao ligar, quando a pessoa pede
//! (`AoLigar`).

use std::path::{Path, PathBuf};

use gpui_kit::component::TitleBar;
use gpui_kit::*;

use crate::{atualizacao, celular::Celular, motor::Motor, ui};

/// A janela principal e o que já se disse e gravou por causa dela.
#[derive(Default)]
struct Principal {
    janela: Option<AnyWindowHandle>,
    /// O que o computador faz ao ligar, como foi gravado por último (`None`: ainda não se olhou).
    ao_ligar: Option<bool>,
}

impl Global for Principal {}

/// Com a janela fechada, o Vitral continua? Com o celular ligado, ou por escolha (Configurações ›
/// Geral › "Seguir com a janela fechada"), e nunca aberto só para leitura (outro Vitral, ou uma
/// migração pela metade, é que tem os dados).
pub fn segue(motor: &Motor) -> bool {
    let c = &motor.config;
    (c.segundo_plano || pelo_celular(c)) && motor.somente_leitura().is_none()
}

/// O celular é que segura o Vitral aberto. Só ele pede o Vitral já ao ligar o computador.
fn pelo_celular(config: &crate::modelo::Config) -> bool {
    config.celular && config.celular_sem_janela
}

/// Liga o que vale com e sem janela. Chamar uma vez, antes da primeira.
pub fn iniciar(motor: &Entity<Motor>, celular: &Entity<Celular>, cx: &mut App) {
    cx.set_global(Principal::default());
    let (do_motor, do_celular) = (motor.clone(), celular.clone());
    cx.observe(motor, move |_, cx| acertar(&do_motor, &do_celular, cx)).detach();
    let (do_motor, do_celular) = (motor.clone(), celular.clone());
    cx.on_app_quit(move |cx| {
        // Os celulares ficam sabendo agora, e não quando a conexão cair de muda.
        do_celular.update(cx, |c, _| c.encerrar());
        // Com a janela aberta, quem encerra é ela, depois de gravar o que é dela.
        if aberta(cx).is_none() && segue(do_motor.read(cx)) {
            do_motor.update(cx, |m, _| m.encerrar_tudo());
        }
        async {}
    })
    .detach();
    acertar(motor, celular, cx);
}

/// A janela principal, se está aberta.
fn aberta(cx: &App) -> Option<AnyWindowHandle> {
    let janela = cx.global::<Principal>().janela?;
    cx.windows().contains(&janela).then_some(janela)
}

/// O que muda com as Configurações (se fechar a janela encerra, o que o computador abre ao ligar) e
/// o que se pediu com a janela fechada (o clique num aviso).
fn acertar(motor: &Entity<Motor>, celular: &Entity<Celular>, cx: &mut App) {
    let m = motor.read(cx);
    let (segue, ao_ligar, config) = (segue(m), m.config.celular_ao_ligar && pelo_celular(&m.config), m.dados.config.clone());
    let (clicou, sem_janela) = (m.pedido_sem_janela, aberta(cx).is_none());
    let abrir = clicou.is_some() || m.pedido_de_abrir.is_some() && sem_janela;
    cx.set_quit_mode(if segue { QuitMode::Explicit } else { QuitMode::Default });
    let quer = segue && ao_ligar;
    if cx.global::<Principal>().ao_ligar != Some(quer) {
        cx.global_mut::<Principal>().ao_ligar = Some(quer);
        cx.background_executor()
            .spawn(async move {
                if let Err(erro) = AoLigar::do_usuario(&config).acertar(quer) {
                    eprintln!("vitral: não gravou o que o computador abre ao ligar: {erro}");
                }
            })
            .detach();
    }
    if clicou.is_some() {
        motor.update(cx, |m, _| m.pedido_sem_janela = None);
    }
    // O botão de um aviso velho, clicado com a janela já de volta, não a fecha na cara da pessoa.
    if clicou == Some(true) && sem_janela {
        cx.quit();
    } else if abrir {
        mostrar(motor, celular, cx);
    }
}

/// Um pedido de outra abertura do Vitral: o que ela trouxe (uma pasta, uma conversa nova) e a janela.
pub fn atender(abertura: crate::instancia::Abertura, motor: &Entity<Motor>, celular: &Entity<Celular>, cx: &mut App) {
    if abertura.encerrar {
        return cx.quit();
    }
    // O que o computador roda ao ligar e o fluxo de um script não pedem a janela.
    let sem_janela = abertura.fundo || abertura.fluxo.is_some();
    motor.update(cx, |m, cx| m.pedir_abertura(abertura, cx));
    if !sem_janela {
        mostrar(motor, celular, cx);
    }
}

/// Traz a janela para a frente; fechada, abre outra, como ela estava.
pub fn mostrar(motor: &Entity<Motor>, celular: &Entity<Celular>, cx: &mut App) {
    if let Some(janela) = aberta(cx) {
        let _ = janela.update(cx, |_, window, _| window.activate_window());
        return;
    }
    let opcoes = WindowOptions {
        // O tamanho de quando fechou (e maximizada, se estava); na primeira vez, 1440 por 920.
        window_bounds: Some(ui::arranjo::limites_da_janela(cx)),
        window_min_size: Some(size(px(ui::arranjo::TAMANHO_MINIMO.0), px(ui::arranjo::TAMANHO_MINIMO.1))),
        // Já no nível guardado, para o primeiro quadro não sair com o fundo de outro.
        window_background: crate::fundo_inicial(motor.read(cx).config.transparencia),
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some("vitral".into()),
        ..TitleBar::window_options()
    };
    let (do_motor, do_celular) = (motor.clone(), celular.clone());
    let nova = gpui_kit::open_window(opcoes, cx, move |window, cx| {
        window.set_window_title("Vitral");
        // 10 s depois do primeiro quadro, a versão nova abriu direito.
        window.on_next_frame(|_, cx| atualizacao::primeiro_quadro(cx));
        cx.new(|cx| ui::Janela::new(do_motor, do_celular, window, cx))
    });
    match nova {
        Ok((janela, _)) => {
            cx.global_mut::<Principal>().janela = Some(janela);
            cx.activate(true);
            // O que se pediu com ela fechada (a conversa do aviso clicado) é ela quem atende.
            motor.update(cx, |m, cx| {
                m.janela_ativa = true;
                cx.notify();
            });
        }
        // Na abertura do app, sem janela não há o que fazer; com o celular, ele segue sem ela.
        Err(erro) if segue(motor.read(cx)) => eprintln!("vitral: não abriu a janela: {erro:#}"),
        Err(erro) => panic!("não abriu a janela: {erro:#}"),
    }
}

/// O que o computador abre ao ligar: `vitral --fundo`. No Linux, um `.desktop` na pasta `autostart`
/// (a especificação XDG, que o GNOME, o KDE e os outros seguem); no Windows, um valor na chave `Run`
/// do usuário. O nome é só nosso: um que a pessoa tenha criado fica como está.
struct AoLigar {
    #[cfg(target_os = "linux")]
    arquivo: PathBuf,
    binario: PathBuf,
}

#[cfg(target_os = "linux")]
const NOME_AO_LIGAR: &str = "vitral-fundo.desktop";

impl AoLigar {
    /// `config`: a pasta de configuração do Vitral, ao lado da `autostart`.
    fn do_usuario(#[cfg_attr(not(target_os = "linux"), allow(unused))] config: &Path) -> AoLigar {
        AoLigar {
            #[cfg(target_os = "linux")]
            arquivo: config.parent().unwrap_or(config).join("autostart").join(NOME_AO_LIGAR),
            binario: atualizacao::binario_do_menu().unwrap_or_default(),
        }
    }

    #[cfg(target_os = "linux")]
    fn acertar(&self, quer: bool) -> std::io::Result<()> {
        if !quer || self.binario.as_os_str().is_empty() {
            return match std::fs::remove_file(&self.arquivo) {
                Err(erro) if erro.kind() != std::io::ErrorKind::NotFound => Err(erro),
                _ => Ok(()),
            };
        }
        let texto = format!(
            "[Desktop Entry]\nType=Application\nName=Vitral\nComment={}\nExec={} --fundo\nIcon=vitral\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n",
            tr!("Para o Vitral do celular"),
            atualizacao::linux::argumento_do_exec(&self.binario)
        );
        if std::fs::read_to_string(&self.arquivo).is_ok_and(|t| t == texto) {
            return Ok(());
        }
        if let Some(pasta) = self.arquivo.parent() {
            std::fs::create_dir_all(pasta)?;
        }
        std::fs::write(&self.arquivo, texto)
    }

    #[cfg(windows)]
    fn acertar(&self, quer: bool) -> std::io::Result<()> {
        use windows_sys::Win32::{
            Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
            System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW},
        };
        let largo = |t: &str| t.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        // O `pacote/windows/vitral.iss` tira este mesmo valor ao desinstalar.
        let (chave, nome) = (largo(r"Software\Microsoft\Windows\CurrentVersion\Run"), largo("Vitral"));
        // SAFETY: as cadeias terminam em zero e vivem até a chamada voltar; o tamanho é o do valor.
        let codigo = unsafe {
            if quer && !self.binario.as_os_str().is_empty() {
                let valor = largo(&format!("\"{}\" --fundo", self.binario.display()));
                RegSetKeyValueW(HKEY_CURRENT_USER, chave.as_ptr(), nome.as_ptr(), REG_SZ, valor.as_ptr().cast(), (valor.len() * 2) as u32)
            } else {
                match RegDeleteKeyValueW(HKEY_CURRENT_USER, chave.as_ptr(), nome.as_ptr()) {
                    ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
                    codigo => codigo,
                }
            }
        };
        if codigo == ERROR_SUCCESS { Ok(()) } else { Err(std::io::Error::from_raw_os_error(codigo as i32)) }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
impl AoLigar {
    fn acertar(&self, _: bool) -> std::io::Result<()> {
        let _ = &self.binario;
        Ok(())
    }
}

/// Há ambientes em que a pasta `autostart` não abre nada sozinha: os compositores que se configuram
/// num arquivo. Neles, a tela da opção diz o que pôr lá. O nome é o do `XDG_CURRENT_DESKTOP`.
pub fn ambiente_sem_inicio() -> Option<String> {
    ambiente_do_arquivo(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default())
}

fn ambiente_do_arquivo(ambiente: &str) -> Option<String> {
    let conhecidos = ["Hyprland", "sway", "niri", "river", "i3", "bspwm", "Qtile", "awesome", "dwl"];
    ambiente.split(':').find_map(|a| conhecidos.iter().find(|c| c.eq_ignore_ascii_case(a))).map(|c| c.to_string())
}

#[cfg(test)]
mod testes {
    use super::ambiente_do_arquivo;

    #[cfg(target_os = "linux")]
    #[test]
    fn o_que_abre_ao_ligar_entra_e_sai_sem_tocar_no_dos_outros() {
        let pasta = std::env::temp_dir().join(format!("vitral-ao-ligar-{}", crate::modelo::novo_id()));
        let config = pasta.join("vitral");
        let mut ao_ligar = super::AoLigar::do_usuario(&config);
        ao_ligar.binario = "/casa/meu nome/vitral".into();
        assert_eq!(ao_ligar.arquivo, pasta.join("autostart/vitral-fundo.desktop"));
        // Sem querer, e sem nada lá: nem cria a pasta.
        ao_ligar.acertar(false).unwrap();
        assert!(!pasta.join("autostart").exists());
        ao_ligar.acertar(true).unwrap();
        let texto = std::fs::read_to_string(&ao_ligar.arquivo).unwrap();
        assert!(texto.lines().any(|l| l == "Exec=\"/casa/meu nome/vitral\" --fundo"), "{texto}");
        assert!(texto.starts_with("[Desktop Entry]\nType=Application\n"));
        // O que a pessoa pôs para o app abrir com janela fica.
        let dela = pasta.join("autostart/vitral.desktop");
        std::fs::write(&dela, "meu").unwrap();
        ao_ligar.acertar(true).unwrap();
        ao_ligar.acertar(false).unwrap();
        ao_ligar.acertar(false).unwrap();
        assert!(!ao_ligar.arquivo.exists());
        assert_eq!(std::fs::read_to_string(&dela).unwrap(), "meu");
        std::fs::remove_dir_all(&pasta).unwrap();
    }

    #[test]
    fn so_o_compositor_de_arquivo_pede_a_linha_na_mao() {
        assert_eq!(ambiente_do_arquivo("Hyprland").as_deref(), Some("Hyprland"));
        assert_eq!(ambiente_do_arquivo("sway:wlroots").as_deref(), Some("sway"));
        assert_eq!(ambiente_do_arquivo("ubuntu:GNOME"), None);
        assert_eq!(ambiente_do_arquivo("KDE"), None);
        assert_eq!(ambiente_do_arquivo(""), None);
    }
}
