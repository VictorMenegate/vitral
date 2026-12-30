package com.victormenegate.vitral

import java.util.Optional
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.atomic.AtomicLong
import org.json.JSONArray
import org.json.JSONObject

/** O computador, sem rede: cada conexão tem a fila do que ele manda. */
class PcDeMentira : Ponte {
    /** Tudo o que o celular mandou, na ordem. */
    val recados = CopyOnWriteArrayList<JSONObject>()
    val ois = CopyOnWriteArrayList<JSONObject>()
    private val filas = ConcurrentHashMap<Long, LinkedBlockingQueue<Optional<ByteArray>>>()
    private val motivos = ConcurrentHashMap<Long, Int>()
    private val numeros = AtomicLong(0)

    @Volatile var nome = "Oficina"
    @Volatile var versao = "9.9.9"

    /** O que acontece numa tentativa: nulo conecta, 0 é "não achei" e o resto é o `Fim`. */
    @Volatile var recusa: Int? = null

    /** Roda no meio de uma tentativa: é onde um teste a segura. */
    @Volatile var aoConectar: () -> Unit = {}

    /** O que o computador faz com um recado; por padrão, nada. */
    @Volatile var aoReceber: PcDeMentira.(JSONObject) -> Unit = {}
    @Volatile var aoPedir: (JSONObject, ByteArray) -> ByteArray? = { _, _ -> null }
    @Volatile var aberta = 0L

    fun manda(quadro: JSONObject) {
        filas[aberta]?.put(Optional.of(quadro.toString().toByteArray()))
    }

    fun cai(motivo: Int = 0) {
        val n = aberta
        aberta = 0
        motivos[n] = motivo
        filas[n]?.put(Optional.empty())
    }

    fun mandaLista(vararg linhas: JSONObject) = manda(JSONObject().put("t", "lista").put("tudo", true).put("fim", true).put("chats", JSONArray(linhas.toList())))

    override fun novaChave() = ByteArray(32) { 7 }
    override fun lerConvite(texto: String) =
        if (texto.startsWith("vitral:")) JSONObject().put("destino", JSONObject().put("id", texto.removePrefix("vitral:"))).put("segredo", "s").toString() else null

    override fun abrir(chave: ByteArray) = 1L
    override fun conectar(ponta: Long, destino: String, oi: String, prazoMs: Int): Long {
        ois += JSONObject(oi)
        aoConectar()
        recusa?.let { return -it.toLong() }
        val n = numeros.incrementAndGet()
        filas[n] = LinkedBlockingQueue()
        aberta = n
        return n
    }

    override fun pc(conexao: Long) = JSONObject().put("v", 1).put("app", versao).put("nome", nome).toString()
    override fun mandar(conexao: Long, json: ByteArray): Boolean {
        if (conexao != aberta) return false
        val recado = JSONObject(json.decodeToString())
        recados += recado
        aoReceber(recado)
        return true
    }

    override fun receber(conexao: Long): ByteArray? = filas[conexao]?.take()?.orElse(null)
    override fun pedir(conexao: Long, cabecalho: ByteArray, corpo: ByteArray) = if (conexao == aberta) aoPedir(JSONObject(cabecalho.decodeToString()), corpo) else null
    override fun viva(conexao: Long, prazoMs: Int) = conexao == aberta
    override fun caminho(conexao: Long) = 12
    override fun motivo(conexao: Long) = motivos[conexao] ?: 0
    override fun fechar(conexao: Long) {
        filas[conexao]?.put(Optional.empty())
        if (aberta == conexao) aberta = 0
    }

    override fun redeMudou(ponta: Long) = Unit
    override fun desligar(ponta: Long) = Unit

    companion object {
        fun veio(corpo: String) = byteArrayOf(0) + corpo.toByteArray()
        fun recusou(motivo: String) = byteArrayOf(1) + motivo.toByteArray()

        fun linha(id: String, titulo: String, secao: Int = 3, quando: Long = 1_800_000_000, vararg mais: Pair<String, Any?>) =
            JSONObject().put("id", id).put("titulo", titulo).put("secao", secao).put("agente", "claude").put("quando", quando).put("pasta", "loja")
                .also { mais.forEach { (nome, valor) -> it.put(nome, valor) } }
    }
}
