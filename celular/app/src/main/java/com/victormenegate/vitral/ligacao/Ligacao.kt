package com.victormenegate.vitral.ligacao

import android.content.Context
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Build
import android.os.SystemClock
import android.provider.Settings
import androidx.compose.runtime.Immutable
import com.victormenegate.vitral.BuildConfig
import com.victormenegate.vitral.Fim
import com.victormenegate.vitral.Ponte
import com.victormenegate.vitral.R
import com.victormenegate.vitral.dados.AnexoLocal
import com.victormenegate.vitral.dados.Avisar
import com.victormenegate.vitral.dados.Conversa
import com.victormenegate.vitral.dados.Guarda
import com.victormenegate.vitral.dados.Linha
import com.victormenegate.vitral.dados.Pc
import com.victormenegate.vitral.dados.PorMandar
import com.victormenegate.vitral.dados.Tom
import com.victormenegate.vitral.dados.lista
import com.victormenegate.vitral.dados.objetos
import com.victormenegate.vitral.dados.palavra
import com.victormenegate.vitral.dados.texto
import java.io.File
import java.io.IOException
import java.util.UUID
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** Como está a conexão com o computador. */
enum class Rede {
    Conectando, Ligada,

    /** Ninguém respondeu: desligado, suspenso, sem internet ou com o Vitral fechado. */
    NaoAchei,

    /** O celular é que está sem internet. */
    SemInternet,

    /** O Vitral do computador disse que ia fechar (ou o Celular foi desligado lá). */
    Fechado;

    /** Está ligada, ou por um fio: o que falta ainda vem. */
    val vem get() = this == Ligada || this == Conectando
}

/** Tudo o que a tela mostra. */
@Immutable
data class Vista(
    /** O que está guardado já foi lido: antes disto, não ter computador não quer dizer nada. */
    val carregada: Boolean = false,
    val pcs: List<Pc> = emptyList(),
    val pc: Pc? = null,
    val rede: Rede = Rede.Conectando,
    val secoes: List<String> = emptyList(),
    val linhas: List<Linha> = emptyList(),
    /** Já há uma lista para mostrar, a de agora ou a guardada. */
    val comLista: Boolean = false,
    val conversa: Conversa? = null,
    /** A conversa que estava aberta e foi apagada no computador. */
    val sumiu: String? = null,
    val porMandar: List<PorMandar> = emptyList(),
    /** As conversas que nasceram deste celular: o número da mensagem e a conversa dela. */
    val nascidas: Map<String, String> = emptyMap(),
    /** As cores da janela do computador, como ele as mandou. */
    val cores: Map<String, String> = emptyMap(),
    /** Quantos segundos o relógio do computador está na frente do daqui. */
    val relogio: Long = 0,
    /** O computador que acabou de tirar este celular da lista dele. */
    val removidoDe: String? = null,
    val avisar: Avisar = Avisar.NaHora,
    val dispensada: String = "",
) {
    /** Quantas conversas trabalham agora. A que espera a pessoa não conta: sem ela, não anda. */
    val rodando get() = linhas.count { it.tom == Tom.Roda }
}

sealed interface Resposta {
    class Veio(val bytes: ByteArray) : Resposta {
        val json get() = JSONObject(bytes.decodeToString())
        val lista get() = JSONArray(bytes.decodeToString())
    }

    /** O computador respondeu que não, com o motivo. */
    class Recusou(val motivo: String) : Resposta

    data object SemConexao : Resposta
}

/** Por que não pareou. */
enum class NaoPareou { CodigoErrado, CodigoVencido, NaoAchei }

private class Feito(val chat: String?, val erro: String?)

/**
 * A conversa com o computador: conecta, reconecta e guarda o que ele manda. Tudo o que muda, muda num
 * fio só (`fio`); o que espera a rede corre por fora dele.
 *
 * A conexão só existe enquanto alguém a quer (`querer`): a tela, o aviso de que algo acabou, a olhada
 * de vez em quando. Sem ninguém, a ponta fecha e o app não gasta bateria.
 */
class Ligacao(
    private val app: Context,
    private val guarda: Guarda,
    private val ponte: Ponte,
    base: CoroutineDispatcher = Dispatchers.Default,
    private val rede: CoroutineDispatcher = Dispatchers.IO,
) {
    private val fio = base.limitedParallelism(1)
    private val saida = rede.limitedParallelism(1)
    private val escopo = CoroutineScope(SupervisorJob() + fio)

    private val _vista = MutableStateFlow(Vista())
    val vista: StateFlow<Vista> = _vista.asStateFlow()

    /** O que fazer quando a lista muda: os avisos. */
    var aoMudarALista: (List<Linha>) -> Unit = {}

    private var ponta = 0L
    private var conexao = 0L
    private var laco: Job? = null
    private var despachando: Job? = null
    private var soltando: Job? = null
    private var guardando: Job? = null
    private val querem = mutableSetOf<String>()

    /** Corta a espera entre uma tentativa e outra. */
    private val acorda = Channel<Unit>(Channel.CONFLATED)
    private val esperando = HashMap<String, CompletableDeferred<Feito?>>()

    /** Quantas listas inteiras já vieram do computador: é por onde a olhada sabe que a dela chegou. */
    private val listas = MutableStateFlow(0)
    private var naFrente = false

    /** Com o código de um computador na mão, a conexão com o de antes não volta por baixo. */
    private var pareando = false
    private var comRede = true

    // Como vieram do computador, para guardar iguais.
    private var linhasCruas = LinkedHashMap<String, JSONObject>()
    private var chegando: LinkedHashMap<String, JSONObject>? = null
    private var blocosCrus: List<JSONObject> = emptyList()
    private var cabecaCrua: JSONObject? = null
    private var olaCru: JSONObject? = null

    init {
        noFio {
            carregar()
            guarda.limparAnexos()
        }
        vigiarARede()
    }

    private fun noFio(o: suspend CoroutineScope.() -> Unit) = escopo.launch(block = o)

    // ---------- quem quer a conexão ----------

    fun querer(quem: String) = noFio {
        soltando?.cancel()
        querem += quem
        garantir()
    }

    fun largar(quem: String) = noFio {
        querem -= quem
        if (querem.isEmpty()) {
            soltando?.cancel()
            // Quem só passou por outro app volta e a conexão ainda está aqui.
            soltando = noFio {
                delay(ESPERA_PARA_SOLTAR)
                guardarConversa()
                desconectar()
                val velha = ponta
                ponta = 0
                if (velha != 0L) withContext(NonCancellable + rede) { ponte.desligar(velha) }
            }
        }
    }

    /** O app está na frente? Só com ele à vista o computador manda a conversa aberta. */
    fun frente(naFrente: Boolean) = noFio {
        this@Ligacao.naFrente = naFrente
        mandar(JSONObject().put("t", "tela").put("acesa", naFrente))
        if (naFrente) conferir() else guardarConversa()
    }

    /** O "Tentar agora": corta a espera e já mostra que está tentando. */
    fun tentar() = noFio {
        if (conexao == 0L) redeEsta(Rede.Conectando)
        conferir()
    }

    private fun garantir(ja: Long = 0) {
        if (laco?.isActive != true && !pareando && querem.isNotEmpty() && guarda.atual != null) laco = noFio { manter(ja) }
    }

    private fun desconectar() {
        laco?.cancel()
        laco = null
        if (conexao != 0L) ponte.fechar(conexao)
        conexao = 0
        // Quem espera estar ligada para mandar algo (`Entrega`) não pode ver a de antes.
        redeEsta(Rede.Conectando)
    }

    /** A conexão que morreu calada (o celular dormiu, a rede trocou) parece viva: pergunta e, sem
     * resposta, derruba, que a volta é na hora. */
    private fun conferir() {
        val agora = conexao
        if (agora == 0L) {
            acorda.trySend(Unit)
            garantir()
            return
        }
        noFio {
            val viva = withContext(rede) { ponte.viva(agora, 3_000) }
            if (conexao != agora) return@noFio
            if (!viva) ponte.fechar(agora) else if (comRede) redeEsta(Rede.Ligada)
        }
    }

    // ---------- a conexão ----------

    /** Uma conexão depois da outra, enquanto alguém quiser. `ja`: a que o pareamento abriu. */
    private suspend fun manter(ja: Long) {
        var aberta = ja
        var falhas = 0
        // Ele disse que ia fechar: enquanto não voltar, é isso, e não "não achei".
        var fechou = false
        while (true) {
            val pc = guarda.atual ?: return
            if (aberta == 0L) {
                if (falhas == 0) redeEsta(if (comRede) Rede.Conectando else Rede.SemInternet)
                aberta = conectar(pc.destino, null, 12_000)
            }
            if (aberta > 0) {
                val comecou = SystemClock.elapsedRealtime()
                val motivo = conversar(aberta, pc)
                fechou = motivo == Fim.DESLIGADO
                when (motivo) {
                    Fim.REMOVIDO, Fim.NAO_AUTORIZADO -> return foraDoPc(pc)
                    Fim.DESLIGADO -> {
                        falhas = 2
                        redeEsta(Rede.Fechado)
                    }
                    // A que mal abriu e já caiu conta como falha: sem isto, ela tentaria sem parar.
                    else -> falhas = if (SystemClock.elapsedRealtime() - comecou < 5_000) falhas + 1 else 0
                }
            } else {
                when (-aberta.toInt()) {
                    Fim.REMOVIDO, Fim.NAO_AUTORIZADO -> return foraDoPc(pc)
                    else -> {
                        falhas++
                        redeEsta(if (!comRede) Rede.SemInternet else if (fechou) Rede.Fechado else Rede.NaoAchei)
                    }
                }
            }
            aberta = 0
            if (falhas > 0) withTimeoutOrNull(ESPERAS[minOf(falhas, ESPERAS.size) - 1]) { acorda.receive() }
        }
    }

    private suspend fun conectar(destino: String, segredo: String?, prazoMs: Int): Long {
        val oi = JSONObject().put("v", 1).put("app", BuildConfig.VERSION_NAME).put("aparelho", nomeDoAparelho()).put("segredo", segredo).toString()
        // Sem deixar cancelar: a conexão que abrisse depois ficaria perdida, sem ninguém para a fechar.
        val aberta = withContext(NonCancellable) {
            withContext(rede) {
                if (ponta == 0L) ponta = ponte.abrir(guarda.chave)
                if (ponta == 0L) 0L else ponte.conectar(ponta, destino, oi, prazoMs)
            }
        }
        try {
            currentCoroutineContext().ensureActive()
        } catch (cancelada: Exception) {
            if (aberta > 0) ponte.fechar(aberta)
            throw cancelada
        }
        return aberta
    }

    /** A conexão aberta, até ela acabar. Volta com o motivo (`Fim`). */
    private suspend fun conversar(n: Long, antes: Pc): Int {
        conexao = n
        conhecer(n, antes)
        redeEsta(Rede.Ligada)
        chegando = null
        mandar(JSONObject().put("t", "tela").put("acesa", naFrente))
        _vista.value.conversa?.let { aberta ->
            // O computador manda tudo de novo: o que está na tela passa a ser o guardado.
            _vista.update { it.copy(conversa = aberta.copy(guardada = true)) }
            mandar(JSONObject().put("t", "abrir").put("chat", aberta.chat))
        }
        despachar()
        try {
            withContext(rede) {
                while (true) {
                    val bytes = ponte.receber(n) ?: break
                    val quadro = try {
                        JSONObject(bytes.decodeToString())
                    } catch (_: JSONException) {
                        continue
                    }
                    withContext(fio) { tratar(quadro) }
                }
            }
            return ponte.motivo(n)
        } finally {
            if (conexao == n) conexao = 0
            ponte.fechar(n)
            esperando.values.forEach { it.complete(null) }
            esperando.clear()
        }
    }

    /** O computador disse o nome, a versão e onde está agora: é por ali que se volta a ele. */
    private fun conhecer(n: Long, antes: Pc) {
        val oi = try {
            JSONObject(ponte.pc(n))
        } catch (_: JSONException) {
            return
        }
        val agora = antes.copy(
            nome = oi.palavra("nome").ifEmpty { antes.nome },
            versao = oi.palavra("app"),
            destino = oi.optJSONObject("destino")?.toString() ?: antes.destino,
        )
        if (agora != antes) guarda.guardar(agora)
        _vista.update { it.copy(pcs = guarda.pcs, pc = agora) }
    }

    private fun redeEsta(rede: Rede) = _vista.update { it.copy(rede = rede) }

    /** Tirado da lista do computador: nada do que veio dele fica no celular. */
    private fun foraDoPc(pc: Pc) {
        guarda.esquecer(pc.id)
        carregar()
        _vista.update { it.copy(removidoDe = pc.nome) }
        laco = null
        garantir()
    }

    private fun mandar(quadro: JSONObject) {
        val n = conexao
        if (n == 0L) return
        val bytes = quadro.toString().toByteArray()
        // Num fio próprio, na ordem: com a rede ruim, a escrita espera.
        escopo.launch(saida) { ponte.mandar(n, bytes) }
    }

    private fun vigiarARede() {
        val redes = app.getSystemService(ConnectivityManager::class.java) ?: return
        // Quem abre o app já sem rede não recebe aviso nenhum do Android.
        comRede = redes.activeNetwork != null
        val mudou: (Boolean) -> Unit = { com ->
            noFio {
                comRede = com
                val p = ponta
                if (p != 0L) withContext(rede) { ponte.redeMudou(p) }
                // A conexão aberta aguenta uma falta curta: ela segue lá, mas a tela já diz.
                if (com) conferir() else redeEsta(Rede.SemInternet)
            }
        }
        try {
            redes.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
                override fun onAvailable(network: Network) {
                    mudou(true)
                }

                override fun onLinkPropertiesChanged(network: Network, propriedades: LinkProperties) {
                    mudou(true)
                }

                override fun onLost(network: Network) {
                    val outra = redes.getNetworkCapabilities(redes.activeNetwork)?.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) == true
                    mudou(outra)
                }
            })
        } catch (_: RuntimeException) {
            // Alguns aparelhos recusam: sem o aviso, a reconexão fica por conta das tentativas.
        }
    }

    private fun nomeDoAparelho(): String {
        val dado = Settings.Global.getString(app.contentResolver, Settings.Global.DEVICE_NAME)
        return dado?.takeIf { it.isNotBlank() } ?: Build.MODEL.orEmpty()
    }

    // ---------- os computadores ----------

    /** Entra com o convite do QR code (ou colado). Nulo: entrou. */
    suspend fun parear(texto: String): NaoPareou? = withContext(fio) {
        val convite = withContext(rede) { ponte.lerConvite(texto) }?.let(::JSONObject) ?: return@withContext NaoPareou.CodigoErrado
        val destino = convite.optJSONObject("destino") ?: return@withContext NaoPareou.CodigoErrado
        guardarConversa()
        desconectar()
        soltando?.cancel()
        pareando = true
        val n = try {
            conectar(destino.toString(), convite.palavra("segredo"), 25_000)
        } finally {
            pareando = false
        }
        if (n <= 0) {
            garantir()
            return@withContext if (n == 0L) NaoPareou.NaoAchei else NaoPareou.CodigoVencido
        }
        val pc = Pc(destino.palavra("id"), "", destino.toString(), "")
        guarda.guardar(guarda.pcs.find { it.id == pc.id }?.copy(destino = pc.destino) ?: pc)
        guarda.atual = pc
        carregar()
        if (querem.isEmpty()) ponte.fechar(n) else garantir(n)
        null
    }

    fun trocarDePc(id: String) = noFio {
        val outro = guarda.pcs.find { it.id == id } ?: return@noFio
        guardarConversa()
        desconectar()
        guarda.atual = outro
        carregar()
        garantir()
    }

    fun esquecerPc(id: String) = noFio {
        val daVez = guarda.atual?.id == id
        if (daVez) desconectar()
        guarda.esquecer(id)
        if (daVez) carregar() else _vista.update { it.copy(pcs = guarda.pcs) }
        garantir()
    }

    fun viuRemocao() = noFio { _vista.update { it.copy(removidoDe = null) } }

    /** Direto (positivo) ou pelo relay (negativo), com a ida e volta em ms; 0 sem conexão. */
    suspend fun caminho(): Int = withContext(fio) { if (conexao == 0L) 0 else ponte.caminho(conexao) }

    // ---------- o que está guardado ----------

    /** O computador de agora, com a última lista que ele mandou. */
    private fun carregar() {
        val pc = guarda.atual
        val salva = pc?.let { guarda.lista(it.id) }
        olaCru = salva?.optJSONObject("ola")
        linhasCruas = salva?.optJSONArray("chats").objetos().associateByTo(LinkedHashMap()) { it.palavra("id") }
        blocosCrus = emptyList()
        cabecaCrua = null
        _vista.value = Vista(
            carregada = true,
            pcs = guarda.pcs,
            pc = pc,
            linhas = emOrdem(),
            comLista = salva != null,
            porMandar = guarda.porMandar.filter { it.pc == pc?.id },
            avisar = guarda.avisar,
            dispensada = guarda.dispensada,
        ).comOla(olaCru)
    }

    private fun Vista.comOla(ola: JSONObject?): Vista {
        if (ola == null) return this
        val cores = ola.optJSONObject("cores")
        return copy(
            secoes = ola.optJSONArray("secoes").lista { lista, i -> lista.optString(i) },
            cores = cores?.keys()?.asSequence()?.associateWith { cores.optString(it) }.orEmpty(),
            relogio = if (ola.has("daqui")) ola.optLong("agora") - ola.optLong("daqui") else relogio,
        )
    }

    /** As linhas como a lista do computador as ordena: por seção e, nela, da mais recente. */
    private fun emOrdem() = linhasCruas.values.map(Linha::de).sortedWith(compareBy(Linha::secao).thenByDescending(Linha::quando))

    private fun guardarLista() {
        val pc = guarda.atual ?: return
        guardando?.cancel()
        // Ela muda várias vezes por segundo com algo rodando.
        guardando = noFio {
            delay(2.seconds)
            guarda.gravarLista(pc.id, JSONObject().put("chats", JSONArray(linhasCruas.values)).put("ola", olaCru))
        }
    }

    private fun guardarConversa() {
        val aberta = _vista.value.conversa ?: return
        val pc = guarda.atual ?: return
        if (aberta.guardada || cabecaCrua == null) return
        guarda.gravarConversa(pc.id, aberta.chat, JSONObject().put("cabeca", cabecaCrua).put("blocos", JSONArray(blocosCrus)).put("antes", aberta.antes))
    }

    // ---------- o que vem do computador ----------

    private fun tratar(quadro: JSONObject) {
        when (quadro.palavra("t")) {
            "ola" -> {
                quadro.put("daqui", System.currentTimeMillis() / 1000)
                olaCru = quadro
                _vista.update { it.comOla(quadro) }
            }
            "lista" -> lista(quadro)
            "conversa" -> conversa(quadro)
            "sumiu" -> _vista.update { if (it.conversa?.chat == quadro.palavra("chat")) it.copy(conversa = null, sumiu = quadro.palavra("chat")) else it }
            "feito" -> esperando.remove(quadro.palavra("n"))?.complete(Feito(quadro.texto("chat"), quadro.texto("erro")))
        }
    }

    private fun lista(quadro: JSONObject) {
        if (quadro.optBoolean("tudo")) chegando = LinkedHashMap()
        // A lista inteira vem em partes: a de antes fica na tela até a nova acabar de chegar.
        val linhas = chegando ?: linhasCruas
        quadro.optJSONArray("fora").lista { lista, i -> lista.optString(i) }.forEach(linhas::remove)
        quadro.optJSONArray("chats").objetos().forEach { linhas[it.palavra("id")] = it }
        if (!quadro.optBoolean("fim")) return
        linhasCruas = linhas
        chegando = null
        val prontas = emOrdem()
        _vista.update { it.copy(linhas = prontas, comLista = true) }
        guardarLista()
        aoMudarALista(prontas)
        listas.update { it + 1 }
    }

    private fun conversa(quadro: JSONObject) {
        val aberta = _vista.value.conversa?.takeIf { it.chat == quadro.palavra("chat") } ?: return
        quadro.optJSONArray("blocos")?.let { blocosCrus = (if (aberta.guardada) emptyList() else blocosCrus).take(quadro.optInt("de")) + it.objetos() }
        quadro.optJSONObject("cabeca")?.let { cabecaCrua = it }
        _vista.update { it.copy(conversa = aberta.com(quadro)) }
    }

    // ---------- o que a pessoa faz ----------

    fun abrir(chat: String) = noFio {
        val pc = guarda.atual ?: return@noFio
        if (_vista.value.conversa?.chat != chat) {
            guardarConversa()
            val salva = guarda.conversa(pc.id, chat)
            blocosCrus = salva?.optJSONArray("blocos").objetos()
            cabecaCrua = salva?.optJSONObject("cabeca")
            val conversa = salva?.let { Conversa(chat).com(it) } ?: Conversa(chat)
            _vista.update { it.copy(conversa = conversa.copy(guardada = true), sumiu = null) }
        } else {
            // A mesma, de novo (o celular girou): o computador a manda inteira outra vez.
            guardarConversa()
            _vista.update { it.copy(conversa = it.conversa?.copy(guardada = true)) }
        }
        mandar(JSONObject().put("t", "abrir").put("chat", chat))
    }

    fun fechar() = noFio {
        guardarConversa()
        _vista.update { it.copy(conversa = null) }
        mandar(JSONObject().put("t", "fechar"))
    }

    /** As mensagens de antes da primeira que está na tela. */
    fun antes() = noFio { mandar(JSONObject().put("t", "antes")) }

    fun lido(chat: String) = noFio { mandar(JSONObject().put("t", "lido").put("chat", chat)) }

    /** Faz algo numa conversa. Nulo: feito. Senão, por que não. */
    suspend fun fazer(chat: String, acao: String, vararg campos: Pair<String, Any?>): String? = withContext(fio) {
        val corpo = JSONObject().put("a", acao)
        campos.forEach { (nome, valor) -> corpo.put(nome, valor) }
        val feito = agir(novoNumero(), chat, corpo)
        if (feito == null) app.getString(R.string.sem_conexao) else feito.erro
    }

    private suspend fun agir(n: String, chat: String, acao: JSONObject): Feito? {
        val por = conexao
        if (por == 0L) return null
        val feito = CompletableDeferred<Feito?>()
        esperando[n] = feito
        mandar(acao.put("t", "acao").put("n", n).put("chat", chat))
        val veio = withTimeoutOrNull(20.seconds) { feito.await() }
        esperando.remove(n)
        if (veio == null && conexao == por) conferir()
        return veio
    }

    /** Pergunta algo ao computador e espera a resposta. */
    suspend fun pedir(oque: JSONObject, corpo: ByteArray = ByteArray(0)): Resposta {
        val n = withContext(fio) { conexao }
        if (n == 0L) return Resposta.SemConexao
        val bytes = withContext(rede) { ponte.pedir(n, oque.toString().toByteArray(), corpo) }
        return when {
            bytes == null || bytes.isEmpty() -> Resposta.SemConexao
            bytes[0].toInt() == 0 -> Resposta.Veio(bytes.copyOfRange(1, bytes.size))
            else -> Resposta.Recusou(String(bytes, 1, bytes.size - 1))
        }
    }

    // ---------- as mensagens que esperam ----------

    /** Manda uma mensagem, agora ou quando houver conexão. Volta com o número dela. */
    fun mandarMensagem(chat: String, texto: String, anexos: List<AnexoLocal>, depois: Boolean = false, pasta: String? = null, modelo: String? = null): String {
        val n = novoNumero()
        noFio {
            val pc = guarda.atual ?: return@noFio
            saidaMudou(guarda.porMandar + PorMandar(n, pc.id, chat, texto, anexos, depois, pasta, modelo))
            despachar()
        }
        return n
    }

    fun mandarDeNovo(n: String) = noFio {
        // Os anexos sobem de novo: o computador pode já ter apagado os que recebeu.
        saidaMudou(guarda.porMandar.map { m -> if (m.n == n) m.copy(erro = null, anexos = m.anexos.map { it.copy(subiu = null) }) else m })
        despachar()
    }

    /** Desiste de uma mensagem que não foi. */
    fun desistir(n: String) = noFio {
        guarda.porMandar.find { it.n == n }?.anexos?.forEach { File(it.arquivo).delete() }
        saidaMudou(guarda.porMandar.filter { it.n != n })
    }

    /** Espera uma mensagem chegar lá (a resposta escrita na notificação). Nulo: chegou. Senão, por que não. */
    suspend fun esperarASaida(n: String): String? {
        // Depois do que já foi pedido ao fio: antes disso, não estar na fila não quer dizer que foi.
        withContext(fio) {}
        val vista = withTimeoutOrNull(40.seconds) { vista.first { v -> v.carregada && v.porMandar.none { it.n == n && it.erro == null } } }
        return if (vista == null) app.getString(R.string.vai_quando_conectar) else vista.porMandar.find { it.n == n }?.erro
    }

    private fun saidaMudou(todas: List<PorMandar>) {
        guarda.porMandar = todas
        _vista.update { v -> v.copy(porMandar = todas.filter { it.pc == v.pc?.id }) }
    }

    private fun trocar(m: PorMandar) = saidaMudou(guarda.porMandar.map { if (it.n == m.n) m else it })

    /** Uma por vez, na ordem em que foram escritas. */
    private fun despachar() {
        if (despachando?.isActive == true) return
        despachando = noFio {
            var seguidas = 0
            while (conexao != 0L) {
                val m = guarda.porMandar.firstOrNull { it.pc == guarda.atual?.id && it.erro == null } ?: break
                if (entregar(m)) {
                    seguidas = 0
                } else if (conexao != 0L) {
                    // A conexão está viva e ele é que não respondeu. O mesmo número não vale duas vezes
                    // lá; depois de umas tentativas, quem decide é a pessoa.
                    if (++seguidas == TENTATIVAS) trocar(m.copy(erro = app.getString(R.string.sem_resposta))) else delay(3.seconds)
                    seguidas %= TENTATIVAS
                }
            }
        }
    }

    /** Falso se não veio resposta (a conexão caiu, ou o computador demorou): a mensagem fica. */
    private suspend fun entregar(m: PorMandar): Boolean {
        var mensagem = m
        for (i in m.anexos.indices) {
            val anexo = mensagem.anexos[i]
            if (anexo.subiu != null) continue
            val bytes = try {
                withContext(rede) { File(anexo.arquivo).readBytes() }
            } catch (_: IOException) {
                trocar(mensagem.copy(erro = app.getString(R.string.anexo_sumiu, anexo.nome)))
                return true
            }
            when (val resposta = pedir(JSONObject().put("q", "subir").put("nome", anexo.nome), bytes)) {
                is Resposta.Veio -> {
                    val subiu = anexo.copy(subiu = resposta.json.palavra("anexo"))
                    mensagem = mensagem.copy(anexos = mensagem.anexos.toMutableList().also { it[i] = subiu })
                    trocar(mensagem)
                }
                is Resposta.Recusou -> {
                    trocar(mensagem.copy(erro = resposta.motivo))
                    return true
                }
                Resposta.SemConexao -> return false
            }
        }
        val nova = m.chat.isEmpty()
        val acao = JSONObject()
            .put("a", if (nova) "nova" else "mandar")
            .put("texto", m.texto)
            .put("anexos", JSONArray(mensagem.anexos.map { it.subiu }))
        if (nova) acao.put("pasta", m.pasta).put("modelo", m.modelo) else acao.put("depois", m.depois)
        val feito = agir(m.n, m.chat, acao) ?: return false
        if (feito.erro != null) {
            trocar(mensagem.copy(erro = feito.erro))
            return true
        }
        m.anexos.forEach { File(it.arquivo).delete() }
        if (nova && feito.chat != null) _vista.update { it.copy(nascidas = it.nascidas + (m.n to feito.chat)) }
        saidaMudou(guarda.porMandar.filter { it.n != m.n })
        return true
    }

    // ---------- os avisos ----------

    fun avisar(quando: Avisar) = noFio {
        guarda.avisar = quando
        _vista.update { it.copy(avisar = quando) }
    }

    fun dispensar(versao: String) = noFio {
        guarda.dispensada = versao
        _vista.update { it.copy(dispensada = versao) }
    }

    /** Uma olhada: conecta, recebe a lista (que avisa o que há de novo) e solta. */
    suspend fun olhar() {
        val antes = listas.value
        querer(OLHADA)
        withTimeoutOrNull(30.seconds) { listas.first { it > antes } }
        largar(OLHADA)
    }

    companion object {
        /** Quem mantém a conexão. */
        const val TELA = "tela"
        const val AVISO = "aviso"
        const val RESPOSTA = "resposta"
        private const val OLHADA = "olhada"

        private val ESPERA_PARA_SOLTAR = 20.seconds
        private const val TENTATIVAS = 3
        private val ESPERAS = listOf(700.milliseconds, 2.seconds, 5.seconds, 10.seconds, 15.seconds)

        fun novoNumero(): String = UUID.randomUUID().toString()
    }
}
