//! Os processos no Linux: cada um roda num escopo próprio do systemd do usuário. Parar o escopo
//! derruba também o que ele abriu, até os shells que o claude separa com setsid (servidores,
//! testes, cargo). Sem systemd, cai num grupo de processos próprio. Nos dois casos o processo morre
//! se o Vitral morrer.

use std::{
    ffi::OsStr,
    io,
    os::unix::process::CommandExt,
    process::{Child, Stdio},
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use super::{Comando, novo_comando};

/// Argumentos do systemd-run que funcionaram aqui; None quando o systemd do usuário não abre
/// escopos (aí vale o grupo de processos).
static SYSTEMD: OnceLock<Option<Vec<String>>> = OnceLock::new();
static CONTADOR: AtomicU64 = AtomicU64::new(0);
/// Os processos de agente abertos (`comando_de_agente`), para a queda derrubar só eles.
static AGENTES: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());

fn systemd() -> Option<&'static Vec<String>> {
    SYSTEMD
        .get_or_init(|| {
            let base: Vec<String> = [
                "--user",
                "--scope",
                "--quiet",
                "--collect",
                // Sem isso o systemd-run troca `$VAR` no comando antes do bash ver.
                "--expand-environment=no",
                "--slice=vitral.slice",
                "-p",
                "TimeoutStopSec=5s",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            // Preso à unidade do próprio Vitral: se ele cair, o systemd para os escopos também.
            let preso = unidade_propria().map(|u| {
                let mut args = base.clone();
                args.extend(["-p".to_string(), format!("BindsTo={u}")]);
                args
            });
            preso.into_iter().chain([base]).find(|args| abre_escopo(args))
        })
        .as_ref()
}

/// A unidade do systemd do usuário em que o Vitral roda (o escopo do app no GNOME, por exemplo).
fn unidade_propria() -> Option<String> {
    let cgroup = std::fs::read_to_string("/proc/self/cgroup").ok()?;
    let caminho = cgroup.lines().find_map(|l| l.strip_prefix("0::"))?;
    let partes: Vec<&str> = caminho.split('/').collect();
    let gerente = partes
        .iter()
        .position(|p| p.starts_with("user@") && p.ends_with(".service"))?;
    let ultima = *partes.last()?;
    (partes.len() > gerente + 1 && (ultima.ends_with(".scope") || ultima.ends_with(".service")))
        .then(|| ultima.to_string())
}

/// Testa os argumentos com um `true`, uma vez só: se o systemd-run falhar depois, o claude nem roda.
fn abre_escopo(args: &[String]) -> bool {
    let Ok(mut filho) = novo_comando("systemd-run")
        .args(args)
        .arg(format!("--unit={}", nome_unidade("teste")))
        .args(["--", "true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let limite = Instant::now() + Duration::from_secs(3);
    loop {
        match filho.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if Instant::now() < limite => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = filho.kill();
                let _ = filho.wait();
                return false;
            }
        }
    }
}

fn nome_unidade(tipo: &str) -> String {
    let numero = CONTADOR.fetch_add(1, Ordering::Relaxed);
    format!("vitral-{}-{tipo}-{numero}.scope", std::process::id())
}

/// Comando que roda `programa` num escopo novo (ou num grupo próprio, sem systemd). Quem chama
/// acrescenta argumentos, ambiente e pastas normalmente e abre com `abrir`.
pub fn comando(programa: impl AsRef<OsStr>, tipo: &str) -> Comando {
    montar(programa, tipo, systemd())
}

/// O de um agente: o escopo dele não fica preso à unidade do Vitral (`BindsTo`). Preso, o systemd
/// parava o escopo quando o Vitral caía, e o que o agente abriu (o navegador de um atendimento, um
/// servidor) caía junto antes de a abertura seguinte poder poupá-lo (revisão do Codex, 11/12/2026).
/// O agente em si morre com o Vitral pelo PDEATHSIG (ou pelo SIGKILL da queda); as sobras de um fim
/// sem queda saem na abertura seguinte (`limpar_sobras`).
pub fn comando_de_agente(programa: impl AsRef<OsStr>, tipo: &str) -> Comando {
    let solto = systemd().map(|args| sem_vinculo(args));
    let mut comando = montar(programa, tipo, solto.as_ref());
    comando.agente = true;
    comando
}

/// Os argumentos do systemd-run sem o `-p BindsTo=…`.
fn sem_vinculo(args: &[String]) -> Vec<String> {
    let mut saida = Vec::with_capacity(args.len());
    let mut i = 0;
    while i < args.len() {
        if args[i] == "-p" && args.get(i + 1).is_some_and(|p| p.starts_with("BindsTo=")) {
            i += 2;
            continue;
        }
        saida.push(args[i].clone());
        i += 1;
    }
    saida
}

/// Como `comando`, mas sem o escopo do systemd: só o grupo próprio. Para os programas curtos de
/// rede (gh, curl, git), em que um systemd-run a cada chamada pesaria no relógio.
pub fn comando_leve(programa: impl AsRef<OsStr>, tipo: &str) -> Comando {
    montar(programa, tipo, None)
}

fn montar(programa: impl AsRef<OsStr>, tipo: &str, systemd: Option<&Vec<String>>) -> Comando {
    let unidade = systemd.map(|args| (args, nome_unidade(tipo)));
    let mut comando = match &unidade {
        Some((args, nome)) => {
            // No modo escopo, o systemd-run executa o programa no próprio processo: o pid, os
            // pipes, a pasta e o ambiente continuam os mesmos.
            let mut c = novo_comando("systemd-run");
            c.args(args.iter()).arg(format!("--unit={nome}")).arg("--").arg(programa);
            c
        }
        None => novo_comando(programa),
    };
    comando.process_group(0);
    unsafe {
        comando.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
    Comando { comando, unidade: unidade.map(|(_, nome)| nome), agente: false }
}

/// Passa ao processo dois canos nos descritores 3 (o que ele lê) e 4 (o que ele escreve): é como
/// o navegador embutido fala com o Vitral (`--remote-debugging-pipe`), sem porta nenhuma aberta.
/// As pontas ficam no `Comando` até ele abrir o processo e fecham com ele, do lado de cá.
pub fn passar_canos(comando: &mut Comando, leitura: std::os::fd::OwnedFd, escrita: std::os::fd::OwnedFd) {
    use std::os::fd::AsRawFd as _;
    unsafe {
        comando.comando.pre_exec(move || {
            // Primeiro uma cópia acima de 10 de cada ponta: assim pôr uma no 3 não fecha a outra,
            // se ela estava no 3 ou no 4. O `dup2` deixa a cópia aberta no programa novo.
            let (a, b) = (libc::fcntl(leitura.as_raw_fd(), libc::F_DUPFD, 10), libc::fcntl(escrita.as_raw_fd(), libc::F_DUPFD, 10));
            if a < 0 || b < 0 || libc::dup2(a, 3) < 0 || libc::dup2(b, 4) < 0 {
                return Err(io::Error::last_os_error());
            }
            libc::close(a);
            libc::close(b);
            Ok(())
        });
    }
}

/// Abre o processo de `comando` e o escopo dele. O `Command` sai daqui junto: as pontas de pipe que
/// ele guardava (a saída da verificação) fecham.
pub fn abrir(comando: Comando) -> io::Result<(Child, Escopo)> {
    let Comando { mut comando, unidade, agente } = comando;
    let filho = comando.spawn()?;
    if agente {
        let mut agentes = AGENTES.lock().unwrap_or_else(|e| e.into_inner());
        agentes.retain(|pid| e_filho_meu(*pid));
        agentes.push(filho.id());
    }
    let escopo = Escopo { agente, ..Escopo::novo(unidade, filho.id()) };
    Ok((filho, escopo))
}

/// Um processo aberto por `comando`, com o que ele abrir.
pub struct Escopo {
    unidade: Option<String>,
    pid: i32,
    /// O de um agente: depois da queda, nada o derruba (`soltar_na_queda`).
    agente: bool,
}

impl Escopo {
    fn novo(unidade: Option<String>, pid: u32) -> Self {
        Self {
            unidade,
            pid: pid as i32,
            agente: false,
        }
    }

    /// O escopo de um agente que a queda soltou: o desmonte do app não o derruba.
    fn poupado(&self) -> bool {
        self.agente && super::soltos()
    }

    /// SIGTERM em tudo, para cada um fazer a própria limpeza; o systemd mata de vez quem não sair
    /// em 5 s, mesmo que o Vitral já tenha fechado. Só antes de colher o processo (wait).
    pub fn parar(&self) {
        if self.poupado() {
            return;
        }
        match &self.unidade {
            Some(unidade) => parar_unidades(&[unidade.as_str()]),
            None => unsafe {
                libc::killpg(self.pid, libc::SIGTERM);
            },
        }
    }

    /// SIGKILL no grupo e o escopo parado: derruba o que sobrou em segundo plano. Só antes de
    /// colher o processo; depois, o número pode já ser de outro.
    pub fn matar(&self) {
        if self.poupado() {
            return;
        }
        unsafe {
            libc::killpg(self.pid, libc::SIGKILL);
        }
        if let Some(unidade) = &self.unidade {
            parar_unidades(&[unidade.as_str()]);
        }
    }

    /// A memória que o processo e tudo o que ele abriu ocupam agora, em bytes: o `memory.current`
    /// do cgroup do escopo. `None` sem systemd (o grupo de processos não tem conta própria), sem o
    /// controlador de memória no cgroup do usuário ou com o processo fora do escopo.
    pub fn memoria(&self) -> Option<u64> {
        let unidade = self.unidade.as_deref()?;
        let do_processo = std::fs::read_to_string(format!("/proc/{}/cgroup", self.pid)).ok()?;
        memoria_do_cgroup(std::path::Path::new("/sys/fs/cgroup"), &do_processo, unidade)
    }

    /// O processo principal terminou? Não colhe (WNOWAIT), então o número do grupo continua dele.
    #[cfg(test)]
    pub fn terminou(&self) -> bool {
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        let opcoes = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
        let resultado = unsafe { libc::waitid(libc::P_PID, self.pid as libc::id_t, &mut info, opcoes) };
        resultado != 0 || unsafe { info.si_pid() } != 0
    }
}

/// Lê o `memory.current` do cgroup (v2) em que o processo está, pelo texto do `/proc/<pid>/cgroup`
/// dele ("0::/user.slice/…/vitral-12-claude-3.scope"). Só vale se esse cgroup é o da `unidade`: o
/// processo que ainda não entrou no escopo (ou que roda sem ele) está no cgroup do Vitral, e o
/// número seria o do app inteiro.
fn memoria_do_cgroup(raiz: &std::path::Path, do_processo: &str, unidade: &str) -> Option<u64> {
    let caminho = do_processo.lines().find_map(|l| l.strip_prefix("0::"))?.trim().trim_end_matches('/');
    if caminho.rsplit('/').next() != Some(unidade) {
        return None;
    }
    let arquivo = raiz.join(caminho.trim_start_matches('/')).join("memory.current");
    std::fs::read_to_string(arquivo).ok()?.trim().parse().ok()
}

/// Código de saída de um filho que já terminou, sem colhê-lo (WNOWAIT): quem colhe continua sendo
/// o dono do `Child`. -1 se morreu por sinal; `None` enquanto roda ou se já foi colhido.
pub fn codigo_de_saida(pid: u32) -> Option<i32> {
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    let opcoes = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
    let resultado = unsafe { libc::waitid(libc::P_PID, pid as libc::id_t, &mut info, opcoes) };
    if resultado != 0 || unsafe { info.si_pid() } == 0 {
        return None;
    }
    Some(if info.si_code == libc::CLD_EXITED { unsafe { info.si_status() } } else { -1 })
}

/// Colhe o processo numa thread, sem travar quem chamou; se passar do prazo, SIGKILL no grupo.
pub fn colher(pid: u32, prazo: Duration) {
    std::thread::spawn(move || {
        let pid = pid as i32;
        let limite = Instant::now() + prazo;
        let mut status = 0;
        while unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) } == 0 {
            if Instant::now() > limite {
                unsafe {
                    libc::killpg(pid, libc::SIGKILL);
                    libc::waitpid(pid, &mut status, 0);
                }
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
}

/// `systemctl stop` sem esperar o fim da parada (o systemd segue sozinho) e sem travar quem chamou.
fn parar_unidades(unidades: &[&str]) {
    let filho = novo_comando("systemctl")
        .args(["--user", "stop", "--no-block", "--"])
        .args(unidades)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut filho) = filho {
        std::thread::spawn(move || filho.wait());
    }
}

/// Para tudo o que este Vitral abriu (ao fechar a janela ou trocar de pasta). Espera só o pedido
/// chegar ao systemd, que termina a parada sozinho mesmo com o Vitral já fechado.
pub fn encerrar_todos() {
    if SYSTEMD.get().is_none_or(Option::is_none) {
        return;
    }
    // Depois da queda, os escopos dos agentes ficam: só os outros saem.
    let alvos: Vec<String> = if super::soltos() {
        let Ok(saida) = novo_comando("systemctl")
            .args(["--user", "list-units", "--plain", "--no-legend", "--type=scope"])
            .arg(format!("vitral-{}-*", std::process::id()))
            .stderr(Stdio::null())
            .output()
        else {
            return;
        };
        String::from_utf8_lossy(&saida.stdout)
            .lines()
            .filter_map(|l| l.split_whitespace().next())
            .filter(|u| tipo_da_unidade(u).is_some_and(|t| !t.starts_with(super::PREFIXO_DE_AGENTE)))
            .map(str::to_string)
            .collect()
    } else {
        vec![format!("vitral-{}-*.scope", std::process::id())]
    };
    if alvos.is_empty() {
        return;
    }
    let filho = novo_comando("systemctl")
        .args(["--user", "stop", "--no-block"])
        .args(&alvos)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut filho) = filho {
        let limite = Instant::now() + Duration::from_secs(1);
        while matches!(filho.try_wait(), Ok(None)) && Instant::now() < limite {
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::spawn(move || filho.wait());
    }
}

/// Numa queda do Vitral (o pânico da thread da janela): cada agente aberto sai com SIGKILL, sem
/// limpar o que abriu, e o que ele abriu fica no escopo dele (o PDEATHSIG daria SIGTERM, e o agente
/// derrubaria os processos de fundo dele). A próxima abertura não para esses escopos
/// (`limpar_sobras`) e retoma o turno. Sem esperar o cadeado: quem caiu pode estar com ele.
pub fn soltar_na_queda() {
    super::marcar_soltos();
    let agentes = match AGENTES.try_lock() {
        Ok(agentes) => agentes,
        Err(std::sync::TryLockError::Poisoned(envenenado)) => envenenado.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return,
    };
    soltar(&agentes);
}

/// Derruba só os processos `pids` (os que ainda são filhos deste), com SIGKILL: o que eles abriram
/// fica.
fn soltar(pids: &[u32]) {
    for pid in pids.iter().copied().filter(|pid| e_filho_meu(*pid)) {
        // SAFETY: só sinal para um filho deste processo, ainda não colhido (o número é dele).
        unsafe {
            libc::kill(pid as i32, libc::SIGKILL);
        }
    }
}

/// O processo `pid` é filho deste (o número não foi reaproveitado por outro).
fn e_filho_meu(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| {
        // Depois do nome (entre parênteses, pode ter espaço): o estado e o pai.
        stat.rsplit_once(')').and_then(|(_, resto)| resto.split_whitespace().nth(1)).and_then(|pai| pai.parse::<u32>().ok()) == Some(std::process::id())
    })
}

/// Para os escopos que um Vitral que acabou deixou rodando. Roda uma vez, ao abrir.
/// `depois_de_queda`: a última abertura caiu, e os
/// escopos dos agentes dela ficam (o que eles abriram continua; ver `soltar_na_queda`).
pub fn limpar_sobras(depois_de_queda: bool) {
    if systemd().is_none() {
        return;
    }
    let Ok(saida) = novo_comando("systemctl")
        .args(["--user", "list-units", "--plain", "--no-legend", "--type=scope", "vitral-*"])
        .stderr(Stdio::null())
        .output()
    else {
        return;
    };
    let texto = String::from_utf8_lossy(&saida.stdout);
    let sobras: Vec<&str> = texto
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .filter(|unidade| pid_da_unidade(unidade).is_some_and(|pid| !vitral_vivo(pid)))
        .filter(|unidade| !(depois_de_queda && tipo_da_unidade(unidade).is_some_and(|tipo| tipo.starts_with(super::PREFIXO_DE_AGENTE))))
        .collect();
    if !sobras.is_empty() {
        parar_unidades(&sobras);
    }
}

/// O pid do Vitral no nome `vitral-<pid>-<tipo>-<n>.scope`; None para qualquer outro nome.
fn pid_da_unidade(unidade: &str) -> Option<u32> {
    partes_da_unidade(unidade).map(|(pid, _)| pid)
}

/// O tipo no nome `vitral-<pid>-<tipo>-<n>.scope` ("claude", "agenteclaude", "navegador").
fn tipo_da_unidade(unidade: &str) -> Option<&str> {
    partes_da_unidade(unidade).map(|(_, tipo)| tipo)
}

fn partes_da_unidade(unidade: &str) -> Option<(u32, &str)> {
    let resto = unidade.strip_prefix("vitral-")?.strip_suffix(".scope")?;
    let partes: Vec<&str> = resto.split('-').collect();
    let [pid, tipo, numero] = partes[..] else {
        return None;
    };
    numero.parse::<u64>().ok()?;
    (!tipo.is_empty() && tipo.chars().all(|c| c.is_ascii_lowercase())).then_some(())?;
    Some((pid.parse().ok()?, tipo))
}

fn vitral_vivo(pid: u32) -> bool {
    pid == std::process::id()
        || std::fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|nome| nome.starts_with("vitral"))
}

/// Nos testes: o processo some (ou vira zumbi esperando quem o colha) em até 6 s.
#[cfg(test)]
pub fn morre_logo(pid: u32) -> bool {
    let limite = Instant::now() + Duration::from_secs(6);
    loop {
        let estado = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok();
        let vivo = estado.is_some_and(|s| s.rsplit_once(") ").is_some_and(|(_, r)| !r.starts_with('Z')));
        if !vivo {
            return true;
        }
        if Instant::now() > limite {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::processos::esperar;

    #[test]
    fn codigo_de_saida_sem_colher() {
        let mut filho = novo_comando("sh").args(["-c", "exit 3"]).spawn().unwrap();
        let pid = filho.id();
        let limite = Instant::now() + Duration::from_secs(5);
        let mut codigo = None;
        while codigo.is_none() && Instant::now() < limite {
            std::thread::sleep(Duration::from_millis(10));
            codigo = codigo_de_saida(pid);
        }
        assert_eq!(codigo, Some(3));
        // Quem colhe continua sendo o dono do processo.
        assert_eq!(filho.wait().unwrap().code(), Some(3));
        assert_eq!(codigo_de_saida(pid), None);
    }

    #[test]
    fn so_reconhece_os_escopos_do_vitral() {
        assert_eq!(pid_da_unidade("vitral-1234-claude-7.scope"), Some(1234));
        assert_eq!(pid_da_unidade("vitral-99-verificacao-0.scope"), Some(99));
        // O Vitral aberto como serviço e outros nomes parecidos ficam de fora.
        assert_eq!(pid_da_unidade("vitral-1793463195.service"), None);
        assert_eq!(pid_da_unidade("vitral-1234.slice"), None);
        assert_eq!(pid_da_unidade("vitral-teste-claude-1.scope"), None);
        assert_eq!(pid_da_unidade("vitral-1-a-b-2.scope"), None);
        assert_eq!(tipo_da_unidade("vitral-1234-agenteclaude-7.scope"), Some("agenteclaude"));
        let args: Vec<String> = ["--user", "--scope", "-p", "TimeoutStopSec=5s", "-p", "BindsTo=app.scope"].map(String::from).to_vec();
        assert_eq!(sem_vinculo(&args), ["--user", "--scope", "-p", "TimeoutStopSec=5s"]);
    }

    #[test]
    fn parar_derruba_o_que_o_processo_abriu() {
        parar_derruba_o_que_o_processo_abriu_com(systemd());
    }

    #[test]
    fn sem_systemd_o_grupo_de_processos_faz_o_mesmo() {
        parar_derruba_o_que_o_processo_abriu_com(None);
    }

    #[test]
    fn le_a_memoria_do_cgroup_do_escopo() {
        let raiz = std::env::temp_dir().join(format!("vitral-cgroup-{}", crate::modelo::novo_id()));
        let unidade = "vitral-12-claude-3.scope";
        let caminho = format!("user.slice/user-1000.slice/user@1000.service/vitral.slice/{unidade}");
        std::fs::create_dir_all(raiz.join(&caminho)).unwrap();
        std::fs::write(raiz.join(&caminho).join("memory.current"), "3328599654\n").unwrap();
        let do_processo = format!("0::/{caminho}\n");
        assert_eq!(memoria_do_cgroup(&raiz, &do_processo, unidade), Some(3_328_599_654));
        // O processo no cgroup de outra unidade (a do próprio Vitral): o número não é o do chat.
        let do_vitral = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-vitral.scope\n";
        assert_eq!(memoria_do_cgroup(&raiz, do_vitral, unidade), None);
        // cgroup v1 (sem a linha "0::"), arquivo ausente (sem o controlador de memória) e lixo.
        assert_eq!(memoria_do_cgroup(&raiz, "5:memory:/user.slice\n", unidade), None);
        std::fs::remove_file(raiz.join(&caminho).join("memory.current")).unwrap();
        assert_eq!(memoria_do_cgroup(&raiz, &do_processo, unidade), None);
        std::fs::write(raiz.join(&caminho).join("memory.current"), "max\n").unwrap();
        assert_eq!(memoria_do_cgroup(&raiz, &do_processo, unidade), None);
        let _ = std::fs::remove_dir_all(&raiz);
    }

    /// De ponta a ponta, onde há systemd com o controlador de memória: o escopo de verdade diz
    /// quanto ocupa. Sem um dos dois, o teste não tem o que conferir.
    #[test]
    fn o_escopo_de_verdade_diz_a_memoria() {
        let Some(args) = systemd() else {
            return;
        };
        let mut comando = montar("sleep", "teste", Some(args));
        comando.arg("30").stdout(Stdio::null());
        let (mut filho, escopo) = abrir(comando).unwrap();
        // O systemd-run leva um instante para pôr o processo no escopo, e o escopo recém-criado
        // ainda diz 0 (visto em 17/12/2026 com a máquina carregada).
        let limite = Instant::now() + Duration::from_secs(3);
        let mut memoria = None;
        while memoria.is_none_or(|bytes| bytes == 0) && Instant::now() < limite {
            memoria = escopo.memoria();
            std::thread::sleep(Duration::from_millis(50));
        }
        escopo.matar();
        let _ = filho.wait();
        if let Some(bytes) = memoria {
            assert!(bytes > 0 && bytes < 4 * 1024 * 1024 * 1024, "{bytes}");
        }
    }

    fn parar_derruba_o_que_o_processo_abriu_com(systemd: Option<&Vec<String>>) {
        let pasta = std::env::temp_dir().join(format!("vitral-proc-{}", crate::modelo::novo_id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let mut comando = montar("bash", "teste", systemd);
        comando
            .args(["-c", "sleep 60 & echo $! > neto; wait"])
            .current_dir(&pasta)
            .stdout(Stdio::null());
        let (mut filho, escopo) = abrir(comando).unwrap();
        let arquivo = pasta.join("neto");
        let limite = Instant::now() + Duration::from_secs(5);
        let neto = loop {
            if let Some(pid) = std::fs::read_to_string(&arquivo).ok().and_then(|t| t.trim().parse::<u32>().ok()) {
                break pid;
            }
            assert!(Instant::now() < limite, "o neto não abriu");
            std::thread::sleep(Duration::from_millis(20));
        };
        let inicio = Instant::now();
        let status = esperar(&mut filho, &escopo, Duration::from_millis(300));
        assert!(status.is_none(), "devia estourar o prazo");
        assert!(inicio.elapsed() < Duration::from_secs(4));
        assert!(morre_logo(neto), "o neto continuou rodando");
        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// Na queda, o agente sai e o que ele abriu fica: aqui um `sleep` de fundo, como o navegador
    /// de um atendimento.
    #[test]
    fn na_queda_o_agente_sai_e_o_que_ele_abriu_fica() {
        let pasta = std::env::temp_dir().join(format!("vitral-soltar-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let arquivo = pasta.join("neto");
        let mut comando = super::super::comando_de_agente("sh", "teste");
        comando.arg("-c").arg(format!("sleep 30 & echo $! > {}; wait", arquivo.display()));
        let (mut filho, escopo) = abrir(comando).unwrap();
        let limite = Instant::now() + Duration::from_secs(5);
        let neto = loop {
            if let Some(pid) = std::fs::read_to_string(&arquivo).ok().and_then(|t| t.trim().parse::<i32>().ok()) {
                break pid;
            }
            assert!(Instant::now() < limite, "o neto não nasceu");
            std::thread::sleep(Duration::from_millis(20));
        };
        soltar(&[filho.id()]);
        let _ = filho.wait();
        // SAFETY: sinal 0 só pergunta se o processo existe.
        assert_eq!(unsafe { libc::kill(neto, 0) }, 0, "o neto morreu junto com o agente");
        escopo.matar();
        unsafe {
            libc::kill(neto, libc::SIGKILL);
        }
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
