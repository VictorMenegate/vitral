package com.victormenegate.vitral.dados

import androidx.compose.runtime.Immutable
import org.json.JSONArray
import org.json.JSONObject

/*
 * O que o computador manda, já montado lá (`src/ui/mensagens/celular.rs`): as linhas da lista, os
 * blocos da conversa e os pedidos. O que falta num quadro tem um valor que não quebra a tela, para um
 * Vitral mais velho ou mais novo que este app continuar aparecendo.
 */

/** O texto do campo, ou nulo se falta ou é `null` (o `optString` devolveria "null"). */
fun JSONObject.texto(nome: String): String? = if (isNull(nome)) null else optString(nome)

fun JSONObject.palavra(nome: String): String = texto(nome).orEmpty()

fun <T> JSONArray?.lista(ler: (JSONArray, Int) -> T?): List<T> =
    if (this == null) emptyList() else (0 until length()).mapNotNull { ler(this, it) }

fun JSONArray?.objetos(): List<JSONObject> = lista { lista, i -> lista.optJSONObject(i) }

/** Por que uma conversa pede o olhar: a cor do ponto dela na lista. */
enum class Tom {
    Nova, Pedido, Parada, Erro, Roda;

    companion object {
        fun de(nome: String?): Tom? = entries.find { it.name.lowercase() == nome }
    }
}

@Immutable
data class Linha(
    val id: String,
    val titulo: String,
    val secao: Int,
    val agente: String,
    val quando: Long,
    val pasta: String,
    val fixada: Boolean,
    val arquivada: Boolean,
    val tom: Tom?,
    /** "Permissão", "Falhou": o que ela espera de você. */
    val estado: String?,
    /** O que ela faz agora, ou o que está pedindo. */
    val faz: String?,
    /** O começo da resposta que acabou, para a notificação. */
    val fim: String?,
    val pedido: Pedido?,
) {
    companion object {
        fun de(j: JSONObject) = Linha(
            id = j.palavra("id"),
            titulo = j.palavra("titulo"),
            secao = j.optInt("secao"),
            agente = j.palavra("agente"),
            quando = j.optLong("quando"),
            pasta = j.palavra("pasta"),
            fixada = j.optBoolean("fixada"),
            arquivada = j.optBoolean("arquivada"),
            tom = Tom.de(j.texto("tom")),
            estado = j.texto("estado"),
            faz = j.texto("faz"),
            fim = j.texto("fim"),
            pedido = j.optJSONObject("pedido")?.let(Pedido::de),
        )
    }
}

// ---------- a conversa ----------

/** Uma imagem que está no computador: a `n` do item `item` da conversa. */
@Immutable
data class Foto(val item: Int, val n: Int)

private fun JSONObject.fotos(nome: String) = optJSONArray(nome).lista { lista, i -> lista.optJSONArray(i)?.let { Foto(it.optInt(0), it.optInt(1)) } }

/** Trechos de um texto, em letras. */
private fun JSONObject.trechos(nome: String) = optJSONArray(nome).lista { lista, i -> lista.optJSONArray(i)?.let { it.optInt(0) until it.optInt(1) } }

@Immutable
data class Anexo(val nome: String, val imagem: Boolean)

@Immutable
data class Arquivo(val nome: String, val mais: Int, val menos: Int, val novo: Boolean)

/** Um pedaço da conversa. A chave não muda enquanto ele for o mesmo. */
@Immutable
sealed interface Bloco {
    val chave: String

    @Immutable
    data class Dia(override val chave: String, val texto: String) : Bloco

    @Immutable
    data class Nota(override val chave: String, val texto: String) : Bloco

    /** Uma mensagem sua. `quem`: o agente que responde a ela, quando ainda não respondeu. */
    @Immutable
    data class Voce(
        override val chave: String,
        val item: Int,
        val texto: String,
        val em: Long,
        val reforco: String?,
        val anexos: List<Anexo>,
    ) : Bloco

    /** Uma mensagem de outra conversa ou de um bot. */
    @Immutable
    data class De(override val chave: String, val de: String, val texto: String) : Bloco

    /** O trabalho de uma resposta, numa linha que abre nos passos. */
    @Immutable
    data class Trabalho(
        override val chave: String,
        val de: Int,
        val ate: Int,
        val texto: String,
        val vivo: Boolean,
        /** Os trechos do texto que dizem uma falha. */
        val vermelhos: List<IntRange>,
        val arquivos: List<Arquivo>,
        val imagens: List<Foto>,
    ) : Bloco

    /** Um texto do agente. `fim`: o último da resposta, com ela acabada. */
    @Immutable
    data class Resposta(override val chave: String, val texto: String, val em: Long, val fim: Boolean, val imagens: List<Foto>) : Bloco

    @Immutable
    data class Erro(override val chave: String, val titulo: String, val texto: String, val cru: String?) : Bloco

    @Immutable
    data class Plano(override val chave: String, val titulo: String, val texto: String, val aprovado: Boolean, val mudancas: String?) : Bloco

    @Immutable
    data class NoFundo(override val chave: String, val texto: String, val erro: Boolean, val durou: String?) : Bloco

    @Immutable
    data class Revisao(override val chave: String, val de: String, val agente: String, val texto: String) : Bloco

    companion object {
        /**
         * O bloco de um tipo que este app não conhece vira uma nota com o texto dele (vazia, não
         * aparece): ele ocupa o lugar, que é por onde o computador diz o que mudou.
         */
        fun de(j: JSONObject): Bloco {
            val chave = j.palavra("k")
            val texto = j.palavra("texto")
            return when (j.palavra("b")) {
                "dia" -> Dia(chave, texto)
                "voce" -> Voce(
                    chave = chave,
                    item = j.optInt("i"),
                    texto = texto,
                    em = j.optLong("em"),
                    reforco = j.texto("reforco"),
                    anexos = j.optJSONArray("anexos").objetos().map { Anexo(it.palavra("nome"), it.optBoolean("imagem")) },
                )
                "de" -> De(chave, j.palavra("de"), texto)
                "trabalho" -> Trabalho(
                    chave = chave,
                    de = j.optInt("de"),
                    ate = j.optInt("ate"),
                    texto = texto,
                    vivo = j.optBoolean("vivo"),
                    vermelhos = j.trechos("vermelhos"),
                    arquivos = j.optJSONArray("arquivos").objetos().map { Arquivo(it.palavra("nome"), it.optInt("mais"), it.optInt("menos"), it.optBoolean("novo")) },
                    imagens = j.fotos("imagens"),
                )
                "resposta" -> Resposta(chave, texto, j.optLong("em"), j.optBoolean("fim"), j.fotos("imagens"))
                "erro" -> Erro(chave, j.palavra("titulo"), texto, j.texto("cru"))
                "plano" -> Plano(chave, j.palavra("titulo"), texto, j.optBoolean("aprovado"), j.texto("mudancas"))
                "agente" -> NoFundo(chave, texto, j.optBoolean("erro"), j.texto("durou"))
                "revisao" -> Revisao(chave, j.palavra("de"), j.palavra("agente"), texto)
                else -> Nota(chave, texto)
            }
        }
    }
}

/** O que a conversa está fazendo, ou o que dá para fazer com ela parada. */
@Immutable
data class Andamento(val tipo: Tipo, val desde: Long, val quando: Long, val texto: String?) {
    enum class Tipo { Espera, Roda, Parada, Agendada, Falhou, Parou }

    companion object {
        fun de(j: JSONObject): Andamento? {
            val tipo = Tipo.entries.find { it.name.lowercase() == j.palavra("tipo") } ?: return null
            return Andamento(tipo, j.optLong("desde"), j.optLong("quando"), j.texto("faz") ?: j.texto("texto"))
        }
    }
}

@Immutable
data class NaFila(val i: Int, val texto: String, val anexos: Int, val de: String?)

/** O que muda em volta das mensagens: o título, quem responde, os pedidos e a fila. */
@Immutable
data class Cabeca(
    val titulo: String,
    val agente: String,
    val nome: String,
    val modelo: String,
    val esforco: String?,
    val modo: String,
    val pasta: String,
    val fixada: Boolean,
    val arquivada: Boolean,
    val andamento: Andamento?,
    val pedidos: List<Pedido>,
    val fila: List<NaFila>,
    /** A mensagem escrita agora entra na resposta que roda, em vez de esperar a vez. */
    val entra: Boolean,
) {
    val roda get() = andamento?.tipo == Andamento.Tipo.Roda || andamento?.tipo == Andamento.Tipo.Espera

    companion object {
        fun de(j: JSONObject) = Cabeca(
            titulo = j.palavra("titulo"),
            agente = j.palavra("agente"),
            nome = j.palavra("nome"),
            modelo = j.palavra("modelo"),
            esforco = j.texto("esforco"),
            modo = j.palavra("modo"),
            pasta = j.palavra("pasta"),
            fixada = j.optBoolean("fixada"),
            arquivada = j.optBoolean("arquivada"),
            andamento = j.optJSONObject("estado")?.let(Andamento::de),
            pedidos = j.optJSONArray("pedidos").objetos().map(Pedido::de),
            fila = j.optJSONArray("fila").objetos().map { NaFila(it.optInt("i"), it.palavra("texto"), it.optInt("anexos"), it.texto("de")) },
            entra = j.optBoolean("entra"),
        )
    }
}

/** A conversa aberta, como este celular a tem. */
@Immutable
data class Conversa(
    val chat: String,
    val cabeca: Cabeca? = null,
    val blocos: List<Bloco> = emptyList(),
    /** Há mensagens antes da primeira daqui. */
    val antes: Boolean = false,
    /** O texto que o agente está escrevendo. */
    val vivo: String = "",
    /** É a que ficou guardada: o computador ainda não mandou a de agora. */
    val guardada: Boolean = true,
) {
    /** Com o que mudou no computador. O quadro traz os blocos do primeiro que mudou em diante. */
    fun com(quadro: JSONObject): Conversa {
        val mudaram = quadro.optJSONArray("blocos")
        val comeco = if (guardada) emptyList() else blocos
        return copy(
            cabeca = quadro.optJSONObject("cabeca")?.let(Cabeca::de) ?: cabeca,
            blocos = if (mudaram == null) comeco else comeco.take(quadro.optInt("de")) + mudaram.objetos().map(Bloco::de),
            antes = quadro.optBoolean("antes", if (guardada) false else antes),
            vivo = quadro.texto("vivo") ?: ((if (guardada) "" else vivo) + quadro.palavra("mais")),
            guardada = false,
        )
    }
}

// ---------- os pedidos ----------

@Immutable
data class Opcao(val rotulo: String, val descricao: String)

@Immutable
data class Questao(val texto: String, val cabecalho: String, val varias: Boolean, val opcoes: List<Opcao>)

/** Um pedido que espera você: uma permissão, um plano para aprovar ou uma pergunta. */
@Immutable
data class Pedido(
    val id: String,
    val tipo: Tipo,
    val titulo: String,
    val motivo: String?,
    val perigoso: Boolean,
    val negar: String,
    val permitir: String,
    val comando: String?,
    /** As linhas do que ele vai mudar, cada uma com o sinal ("+", "-", " " ou "~"). */
    val linhas: List<Pair<String, String>>,
    /** Os trechos do comando que podem estragar algo, em letras. */
    val vermelhos: List<IntRange>,
    /** O que o "Permitir sempre" libera; nulo quando ele não cabe. */
    val sempre: String?,
    val aviso: String?,
    val fora: Boolean,
    /** A notificação mostra o bastante dele para se permitir por ela. */
    val noAviso: Boolean,
    /** Do plano: o corpo e o modo em que ele segue. */
    val texto: String,
    val depois: String?,
    val questoes: List<Questao>,
) {
    enum class Tipo { Permissao, Plano, Pergunta }

    /** O que ele pede, numa linha: o comando, a pergunta ou, no resto, o título. */
    val emUmaLinha get() = (comando ?: motivo.takeIf { tipo == Tipo.Pergunta } ?: titulo).lineSequence().first()

    companion object {
        fun de(j: JSONObject) = Pedido(
            id = j.palavra("id"),
            tipo = Tipo.entries.find { it.name.lowercase() == j.palavra("tipo") } ?: Tipo.Permissao,
            titulo = j.palavra("titulo"),
            motivo = j.texto("motivo"),
            perigoso = j.optBoolean("perigoso"),
            negar = j.palavra("negar"),
            permitir = j.palavra("permitir"),
            comando = j.texto("comando"),
            linhas = j.optJSONArray("linhas").lista { lista, i -> lista.optJSONArray(i)?.let { it.optString(0) to it.optString(1) } },
            vermelhos = j.trechos("vermelhos"),
            sempre = j.texto("sempre"),
            aviso = j.texto("hook"),
            fora = j.optBoolean("fora"),
            noAviso = j.optBoolean("no_aviso"),
            texto = j.palavra("texto"),
            depois = j.texto("depois"),
            questoes = j.optJSONArray("perguntas").objetos().map { q ->
                Questao(
                    texto = q.palavra("texto"),
                    cabecalho = q.palavra("cabecalho"),
                    varias = q.optBoolean("varias"),
                    opcoes = q.optJSONArray("opcoes").objetos().map { Opcao(it.palavra("rotulo"), it.palavra("descricao")) },
                )
            },
        )
    }
}

// ---------- o que se pede à parte ----------

/** Um passo do trabalho aberto: uma chamada, uma fala do meio ou um pensamento. */
@Immutable
data class Passo(val i: Int, val texto: String, val fala: String?, val erro: Boolean, val roda: Boolean, val durou: String?, val abre: Boolean) {
    companion object {
        fun lista(j: JSONArray) = j.objetos().map {
            Passo(it.optInt("i"), it.palavra("texto"), it.texto("fala"), it.optBoolean("erro"), it.optBoolean("roda"), it.texto("durou"), it.optBoolean("abre"))
        }
    }
}

/** O que há dentro de um passo. */
@Immutable
data class Miolo(val detalhe: String?, val diff: Boolean, val resultado: String?, val erro: Boolean, val imagens: List<Foto>) {
    companion object {
        fun de(j: JSONObject) = Miolo(j.texto("detalhe"), j.optBoolean("diff"), j.texto("resultado"), j.optBoolean("erro"), j.fotos("imagens"))
    }
}

/** Uma escolha da caixa: um modelo, um modo ou um esforço. */
@Immutable
data class Escolha(val valor: String, val nome: String, val descricao: String?, val marcada: Boolean)

@Immutable
data class AgenteComModelos(val agente: String, val nome: String, val modelos: List<Escolha>) {
    companion object {
        fun lista(j: JSONArray?) = j.objetos().map { a ->
            AgenteComModelos(a.palavra("agente"), a.palavra("nome"), escolhas(a.optJSONArray("modelos")))
        }
    }
}

private fun escolhas(j: JSONArray?) = j.objetos().map {
    val versao = it.texto("versao")
    Escolha(it.palavra("valor"), listOfNotNull(it.palavra("nome"), versao).filter(String::isNotEmpty).joinToString(" "), it.texto("descricao"), it.optBoolean("marcado"))
}

@Immutable
data class Opcoes(val agentes: List<AgenteComModelos>, val modos: List<Escolha>, val esforcos: List<Escolha>) {
    companion object {
        fun de(j: JSONObject) = Opcoes(AgenteComModelos.lista(j.optJSONArray("agentes")), escolhas(j.optJSONArray("modos")), escolhas(j.optJSONArray("esforcos")))
    }
}

@Immutable
data class Pasta(val caminho: String, val nome: String, val onde: String)

/** O que uma conversa nova pode escolher, e o agente e o modelo que valem sem ninguém escolher. */
@Immutable
data class ParaNova(val pastas: List<Pasta>, val agentes: List<AgenteComModelos>, val agente: String, val modelo: String) {
    companion object {
        fun de(j: JSONObject) = ParaNova(
            pastas = j.optJSONArray("pastas").objetos().map { Pasta(it.palavra("caminho"), it.palavra("nome"), it.palavra("onde")) },
            agentes = AgenteComModelos.lista(j.optJSONArray("agentes")),
            agente = j.palavra("agente"),
            modelo = j.palavra("modelo"),
        )
    }
}
