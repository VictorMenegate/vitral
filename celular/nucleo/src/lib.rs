//! A porta em JNI da ponte, para o app Android (`Nucleo.kt`).
//!
//! As funções bloqueiam a thread que chama, e o Kotlin as chama fora da thread da tela. Ele nunca
//! recebe um ponteiro: cada ponta e cada conexão tem um número, e um número que já não vale é uma
//! falha comum, não uma queda. Um pânico aqui também vira a falha da função: solto, ele derrubaria o
//! app inteiro.
#![cfg(target_os = "android")]

use std::{
    collections::HashMap,
    ffi::c_void,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, LazyLock, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicI64, Ordering},
    },
    time::Duration,
};

use jni::{
    JNIEnv,
    objects::{JByteArray, JObject, JString},
    sys::{jboolean, jint, jlong},
};
use tokio::runtime::Runtime;
use vitral_ponte::{
    Chave, Convite, Destino, OiDoCelular,
    celular::{Conexao, Falha, Ponta},
};

/// As conexões andam em duas threads próprias, e não nas do Kotlin, que só esperam aqui.
static TOKIO: LazyLock<Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("ponte").enable_all().build().expect("sem threads para a ponte")
});

static PONTAS: LazyLock<Mutex<HashMap<i64, Arc<Ponta>>>> = LazyLock::new(Mutex::default);
/// A conexão e o que o PC disse de si ao recebê-la, em JSON.
static CONEXOES: LazyLock<Mutex<HashMap<i64, Arc<(Conexao, String)>>>> = LazyLock::new(Mutex::default);
static PROXIMO: AtomicI64 = AtomicI64::new(1);

/// O que o `conectar` devolve no lugar do número da conexão: zero é "não achei o PC", e a recusa é
/// o código dela (`vitral_ponte::fim`) negativo.
const NAO_ACHEI: jlong = 0;
const SEM_ENDERECO: jlong = -1000;

type Tabela<T> = Mutex<HashMap<i64, Arc<T>>>;

fn abrir_tabela<T>(tabela: &Tabela<T>) -> MutexGuard<'_, HashMap<i64, Arc<T>>> {
    tabela.lock().unwrap_or_else(PoisonError::into_inner)
}

fn guardar<T>(tabela: &Tabela<T>, valor: T) -> jlong {
    let numero = PROXIMO.fetch_add(1, Ordering::Relaxed);
    abrir_tabela(tabela).insert(numero, Arc::new(valor));
    numero
}

fn pegar<T>(tabela: &Tabela<T>, numero: jlong) -> Option<Arc<T>> {
    abrir_tabela(tabela).get(&numero).cloned()
}

/// Roda `f` e devolve o que ela achou; sem nada ou com pânico, `falha`.
fn guardado<T>(falha: T, f: impl FnOnce() -> Option<T>) -> T {
    catch_unwind(AssertUnwindSafe(f)).ok().flatten().unwrap_or(falha)
}

fn texto(env: &mut JNIEnv, texto: &JString) -> Option<String> {
    Some(env.get_string(texto).ok()?.into())
}

fn prazo(ms: jint) -> Duration {
    Duration::from_millis(ms.max(0) as u64)
}

/// Uma vez, antes de tudo: dá ao código nativo o contexto do app, por onde ele lê o DNS do Android.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_victormenegate_vitral_Nucleo_preparar<'a>(env: JNIEnv<'a>, _: JObject<'a>, contexto: JObject<'a>) {
    static PRONTO: std::sync::Once = std::sync::Once::new();
    PRONTO.call_once(|| {
        guardado((), || {
            let vm = env.get_java_vm().ok()?;
            let global = env.new_global_ref(contexto).ok()?;
            // SAFETY: a máquina virtual e a referência global valem até o processo acabar (a
            // referência nunca é solta, de propósito).
            unsafe { vitral_ponte::install_android_jni_context(vm.get_java_vm_pointer().cast::<c_void>(), global.as_obj().as_raw().cast::<c_void>()) };
            std::mem::forget(global);
            Some(())
        });
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_victormenegate_vitral_Nucleo_novaChave<'a>(env: JNIEnv<'a>, _: JObject<'a>) -> JByteArray<'a> {
    guardado(JByteArray::default(), || env.byte_array_from_slice(&vitral_ponte::nova_chave()).ok())
}

/// O convite que há num texto (o do QR code ou o colado): `{"destino":…,"segredo":"…"}`, ou nulo.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_victormenegate_vitral_Nucleo_lerConvite<'a>(mut env: JNIEnv<'a>, _: JObject<'a>, lido: JString<'a>) -> JString<'a> {
    guardado(JString::default(), || {
        let convite = Convite::ler(&texto(&mut env, &lido)?)?;
        let json = serde_json::json!({ "destino": convite.destino, "segredo": convite.segredo_em_texto() });
        env.new_string(json.to_string()).ok()
    })
}

/// Abre a ponta deste celular: uma por processo. Devolve o número dela, ou zero.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_victormenegate_vitral_Nucleo_abrir<'a>(env: JNIEnv<'a>, _: JObject<'a>, chave: JByteArray<'a>) -> jlong {
    guardado(0, || {
        let chave: Chave = env.convert_byte_array(chave).ok()?.try_into().ok()?;
        Some(guardar(&PONTAS, TOKIO.block_on(Ponta::abrir(&chave, false)).ok()?))
    })
}

/// Conecta e se apresenta. Positivo: o número da conexão. Zero ou negativo: por que não.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_victormenegate_vitral_Nucleo_conectar<'a>(
    mut env: JNIEnv<'a>,
    _: JObject<'a>,
    ponta: jlong,
    destino: JString<'a>,
    oi: JString<'a>,
    prazo_ms: jint,
) -> jlong {
    guardado(NAO_ACHEI, || {
        let ponta = pegar(&PONTAS, ponta)?;
        let destino: Option<Destino> = serde_json::from_str(&texto(&mut env, &destino)?).ok();
        let Some(destino) = destino else { return Some(SEM_ENDERECO) };
        let oi: OiDoCelular = serde_json::from_str(&texto(&mut env, &oi)?).ok()?;
        Some(match TOKIO.block_on(ponta.conectar(&destino, &oi, prazo(prazo_ms))) {
            Ok((conexao, pc)) => guardar(&CONEXOES, (conexao, serde_json::to_string(&pc).unwrap_or_default())),
            Err(Falha::NaoAchei) => NAO_ACHEI,
            Err(Falha::Recusou(codigo)) => -jlong::from(codigo),
            Err(Falha::SemEndereco) => SEM_ENDERECO,
        })
    })
}

/// O que o PC disse de si ao receber a conexão: `{"v":…,"app":"…","nome":"…","destino":…}`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_victormenegate_vitral_Nucleo_pc<'a>(env: JNIEnv<'a>, _: JObject<'a>, conexao: jlong) -> JString<'a> {
    guardado(JString::default(), || env.new_string(&pegar(&CONEXOES, conexao)?.1).ok())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_victormenegate_vitral_Nucleo_mandar<'a>(env: JNIEnv<'a>, _: JObject<'a>, conexao: jlong, json: JByteArray<'a>) -> jboolean {
    guardado(0, || {
        let conexao = pegar(&CONEXOES, conexao)?;
        let json = env.convert_byte_array(json).ok()?;
        Some(jboolean::from(TOKIO.block_on(conexao.0.mandar(&json))))
    })
}

/// Espera o próximo quadro do PC. Nulo: a conexão acabou.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_victormenegate_vitral_Nucleo_receber<'a>(env: JNIEnv<'a>, _: JObject<'a>, conexao: jlong) -> JByteArray<'a> {
    guardado(JByteArray::default(), || {
        let quadro = TOKIO.block_on(pegar(&CONEXOES, conexao)?.0.receber())?;
        env.byte_array_from_slice(&quadro).ok()
    })
}

/// Um pedido avulso. O primeiro byte da resposta diz se deu certo (0) ou se o resto é o motivo (1).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_victormenegate_vitral_Nucleo_pedir<'a>(
    env: JNIEnv<'a>,
    _: JObject<'a>,
    conexao: jlong,
    cabecalho: JByteArray<'a>,
    corpo: JByteArray<'a>,
) -> JByteArray<'a> {
    guardado(JByteArray::default(), || {
        let conexao = pegar(&CONEXOES, conexao)?;
        let (cabecalho, corpo) = (env.convert_byte_array(cabecalho).ok()?, env.convert_byte_array(corpo).ok()?);
        let mut resposta = vec![0];
        match TOKIO.block_on(conexao.0.pedir(&cabecalho, &corpo)) {
            Ok(bytes) => resposta.extend_from_slice(&bytes),
            Err(motivo) => {
                resposta[0] = 1;
                resposta.extend_from_slice(motivo.as_bytes());
            }
        }
        env.byte_array_from_slice(&resposta).ok()
    })
}

/// O PC ainda responde por esta conexão?
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_victormenegate_vitral_Nucleo_viva(_: JNIEnv, _: JObject, conexao: jlong, prazo_ms: jint) -> jboolean {
    guardado(0, || Some(jboolean::from(TOKIO.block_on(pegar(&CONEXOES, conexao)?.0.viva(prazo(prazo_ms))))))
}

/// Por onde os dados passam e a demora da ida e volta, em ms mais um: positivo é direto, negativo é
/// pelo relay e zero é que ainda não se sabe.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_victormenegate_vitral_Nucleo_caminho(_: JNIEnv, _: JObject, conexao: jlong) -> jint {
    guardado(0, || {
        let (direto, demora) = pegar(&CONEXOES, conexao)?.0.caminho()?;
        let ms = i32::try_from(demora.as_millis()).unwrap_or(i32::MAX - 1) + 1;
        Some(if direto { ms } else { -ms })
    })
}

/// O código com que o PC fechou a conexão (`vitral_ponte::fim`), ou zero se ela caiu sozinha.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_victormenegate_vitral_Nucleo_motivo(_: JNIEnv, _: JObject, conexao: jlong) -> jint {
    guardado(0, || pegar(&CONEXOES, conexao)?.0.motivo()?.try_into().ok())
}

/// Fecha a conexão e esquece o número dela; quem esperava em `receber` volta com nulo.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_victormenegate_vitral_Nucleo_fechar(_: JNIEnv, _: JObject, conexao: jlong) {
    guardado((), || {
        let conexao = abrir_tabela(&CONEXOES).remove(&conexao)?;
        // O fechamento fala com as tarefas da conexão: precisa do runtime à mão.
        let _tokio = TOKIO.enter();
        conexao.0.fechar();
        Some(())
    });
}

/// O Android avisou que a rede trocou.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_victormenegate_vitral_Nucleo_redeMudou(_: JNIEnv, _: JObject, ponta: jlong) {
    guardado((), || {
        TOKIO.block_on(pegar(&PONTAS, ponta)?.rede_mudou());
        Some(())
    });
}

/// Fecha a ponta: sem ela o app não fala com relay nenhum, e nada dele gasta bateria.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_victormenegate_vitral_Nucleo_desligar(_: JNIEnv, _: JObject, ponta: jlong) {
    guardado((), || {
        let ponta = abrir_tabela(&PONTAS).remove(&ponta)?;
        TOKIO.block_on(ponta.fechar());
        Some(())
    });
}
