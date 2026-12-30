package com.victormenegate.vitral.dados

import android.content.Context
import android.util.AtomicFile
import androidx.compose.runtime.Immutable
import java.io.File
import java.io.IOException
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** Um computador pareado. `destino`: onde ele estava da última vez, como a ponte o escreve. */
@Immutable
data class Pc(val id: String, val nome: String, val destino: String, val versao: String)

/** Quando o celular avisa que uma conversa acabou ou espera você. */
enum class Avisar { NaHora, DeVezEmQuando, Nunca }

/** Um arquivo escolhido para a mensagem: a cópia dele no app e o nome que o computador deu ao subir. */
@Immutable
data class AnexoLocal(val arquivo: String, val nome: String, val imagem: Boolean, val subiu: String? = null)

/**
 * Uma mensagem que ainda não chegou ao computador. O número é dela para sempre: mandada de novo
 * porque a conexão caiu antes da resposta, o computador sabe que é a mesma.
 */
@Immutable
data class PorMandar(
    val n: String,
    val pc: String,
    /** Vazio: é a primeira de uma conversa nova. */
    val chat: String,
    val texto: String,
    val anexos: List<AnexoLocal> = emptyList(),
    /** Espera a resposta de agora acabar, em vez de entrar nela. */
    val depois: Boolean = false,
    val pasta: String? = null,
    val modelo: String? = null,
    /** O que o computador respondeu quando não aceitou. */
    val erro: String? = null,
)

/**
 * O que fica no celular: a chave dele, os computadores, o que já foi visto (para abrir sem conexão) e
 * o que ainda não foi mandado. Tudo na área do app que não vai para backup nenhum.
 */
class Guarda(contexto: Context, private val nova: () -> ByteArray) {
    private val pasta = contexto.noBackupFilesDir
    private val opcoes = contexto.getSharedPreferences("opcoes", Context.MODE_PRIVATE)

    /** Os anexos que esperam para subir. */
    val anexos = File(pasta, "anexos").apply { mkdirs() }

    /** A chave secreta deste celular, criada na primeira vez. */
    val chave: ByteArray by lazy {
        val arquivo = File(pasta, "chave")
        ler(arquivo)?.takeIf { it.size == 32 } ?: nova().also { gravar(arquivo, it) }
    }

    // ---------- os computadores ----------

    var pcs: List<Pc> = JSONArray(texto("computadores") ?: "[]").objetos().map { Pc(it.palavra("id"), it.palavra("nome"), it.palavra("destino"), it.palavra("versao")) }
        private set(valor) {
            field = valor
            val lista = valor.map { JSONObject().put("id", it.id).put("nome", it.nome).put("destino", it.destino).put("versao", it.versao) }
            gravar("computadores", JSONArray(lista).toString())
        }

    /** O computador de que o app mostra as conversas. */
    var atual: Pc?
        get() = pcs.find { it.id == opcoes.getString("pc", null) } ?: pcs.firstOrNull()
        set(valor) = opcoes.edit().putString("pc", valor?.id).apply()

    fun guardar(pc: Pc) {
        pcs = pcs.filter { it.id != pc.id } + pc
    }

    /** Esquece o computador, tudo o que veio dele e o que ia para ele. */
    fun esquecer(id: String) {
        val chats = lista(id)?.optJSONArray("chats").objetos().map { it.palavra("id") }
        opcoes.edit().apply { chats.forEach { remove("rascunho-$it") } }.apply()
        pcs = pcs.filter { it.id != id }
        doPc(id).deleteRecursively()
        val (dele, outras) = porMandar.partition { it.pc == id }
        dele.forEach { m -> m.anexos.forEach { File(it.arquivo).delete() } }
        porMandar = outras
    }

    // ---------- o que já foi visto ----------

    private fun doPc(id: String) = File(pasta, "pc-" + limpo(id))

    fun lista(pc: String): JSONObject? = json(File(doPc(pc), "lista"))

    fun gravarLista(pc: String, lista: JSONObject) = gravar(File(doPc(pc), "lista"), lista.toString().toByteArray())

    fun conversa(pc: String, chat: String): JSONObject? = json(File(doPc(pc), "c-" + limpo(chat)))

    /** Guarda a conversa e tira a que faz mais tempo que não abre, se já são muitas. */
    fun gravarConversa(pc: String, chat: String, conversa: JSONObject) {
        gravar(File(doPc(pc), "c-" + limpo(chat)), conversa.toString().toByteArray())
        doPc(pc).listFiles { f -> f.name.startsWith("c-") }.orEmpty().sortedByDescending { it.lastModified() }.drop(CONVERSAS_GUARDADAS).forEach { it.delete() }
    }

    // ---------- o que se escreve ----------

    fun rascunho(chat: String): String = opcoes.getString("rascunho-$chat", null).orEmpty()

    fun gravarRascunho(chat: String, texto: String) =
        opcoes.edit().apply { if (texto.isBlank()) remove("rascunho-$chat") else putString("rascunho-$chat", texto) }.apply()

    var porMandar: List<PorMandar> = JSONArray(texto("saida") ?: "[]").objetos().map(::porMandar)
        set(valor) {
            field = valor
            gravar("saida", JSONArray(valor.map(::json)).toString())
        }

    /** Os anexos que ninguém mais vai mandar: o app fechou com eles na caixa, ou no meio da cópia. */
    fun limparAnexos() {
        val vao = porMandar.flatMapTo(HashSet()) { m -> m.anexos.map { it.arquivo } }
        val velho = System.currentTimeMillis() - DIAS_DE_UM_ANEXO * 24 * 3_600_000L
        anexos.listFiles { f -> f.path !in vao && f.lastModified() < velho }.orEmpty().forEach { it.delete() }
    }

    /** A pasta da última conversa que começou aqui: a próxima já vem com ela. */
    var pastaDaNova: String?
        get() = opcoes.getString("pasta-da-nova", null)
        set(valor) = opcoes.edit().putString("pasta-da-nova", valor).apply()

    // ---------- os avisos ----------

    var avisar: Avisar
        get() = Avisar.entries.find { it.name == opcoes.getString("avisar", null) } ?: Avisar.NaHora
        set(valor) = opcoes.edit().putString("avisar", valor.name).apply()

    /** O Android só deixa perguntar uma vez ou duas: a pergunta sai depois do primeiro computador. */
    var pediuAvisos: Boolean
        get() = opcoes.getBoolean("pediu-avisos", false)
        set(valor) = opcoes.edit().putBoolean("pediu-avisos", valor).apply()

    /** O que cada conversa já avisou, para a mesma coisa não avisar duas vezes. */
    var avisados: Map<String, String> = JSONObject(texto("avisados") ?: "{}").let { j -> j.keys().asSequence().associateWith { j.getString(it) } }
        set(valor) {
            if (valor != field) {
                field = valor
                gravar("avisados", JSONObject(valor).toString())
            }
        }

    /** A versão nova do app que a pessoa já dispensou. */
    var dispensada: String
        get() = opcoes.getString("dispensada", null).orEmpty()
        set(valor) = opcoes.edit().putString("dispensada", valor).apply()

    // ---------- os arquivos ----------

    private fun texto(nome: String) = ler(File(pasta, nome))?.decodeToString()?.takeIf { it.startsWith('[') || it.startsWith('{') }

    private fun gravar(nome: String, texto: String) = gravar(File(pasta, nome), texto.toByteArray())

    private fun json(arquivo: File) = try {
        ler(arquivo)?.decodeToString()?.let(::JSONObject)
    } catch (_: JSONException) {
        null
    }

    private fun ler(arquivo: File) = try {
        AtomicFile(arquivo).readFully()
    } catch (_: IOException) {
        null
    }

    private fun gravar(arquivo: File, bytes: ByteArray) {
        arquivo.parentFile?.mkdirs()
        val seguro = AtomicFile(arquivo)
        try {
            val saida = seguro.startWrite()
            try {
                saida.write(bytes)
                seguro.finishWrite(saida)
            } catch (erro: IOException) {
                seguro.failWrite(saida)
            }
        } catch (_: IOException) {
            // Sem espaço no celular: o app segue com o que tem na memória.
        }
    }

    private companion object {
        const val CONVERSAS_GUARDADAS = 40
        const val DIAS_DE_UM_ANEXO = 3

        /** Um nome de arquivo a partir do que veio do computador. */
        fun limpo(id: String) = id.filter { it.isLetterOrDigit() || it == '-' }.take(80)

        fun json(m: PorMandar): JSONObject = JSONObject()
            .put("n", m.n).put("pc", m.pc).put("chat", m.chat).put("texto", m.texto).put("depois", m.depois)
            .put("pasta", m.pasta).put("modelo", m.modelo).put("erro", m.erro)
            .put("anexos", JSONArray(m.anexos.map { JSONObject().put("arquivo", it.arquivo).put("nome", it.nome).put("imagem", it.imagem).put("subiu", it.subiu) }))

        fun porMandar(j: JSONObject) = PorMandar(
            n = j.palavra("n"),
            pc = j.palavra("pc"),
            chat = j.palavra("chat"),
            texto = j.palavra("texto"),
            anexos = j.optJSONArray("anexos").objetos().map { AnexoLocal(it.palavra("arquivo"), it.palavra("nome"), it.optBoolean("imagem"), it.texto("subiu")) },
            depois = j.optBoolean("depois"),
            pasta = j.texto("pasta"),
            modelo = j.texto("modelo"),
            erro = j.texto("erro"),
        )
    }
}
