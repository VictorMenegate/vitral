package com.victormenegate.vitral

import android.app.Application
import android.net.ConnectivityManager
import androidx.test.core.app.ApplicationProvider
import com.victormenegate.vitral.PcDeMentira.Companion.linha
import com.victormenegate.vitral.PcDeMentira.Companion.recusou
import com.victormenegate.vitral.PcDeMentira.Companion.veio
import com.victormenegate.vitral.dados.AnexoLocal
import com.victormenegate.vitral.dados.Bloco
import com.victormenegate.vitral.dados.Guarda
import com.victormenegate.vitral.dados.Pc
import com.victormenegate.vitral.dados.PorMandar
import com.victormenegate.vitral.dados.Tom
import com.victormenegate.vitral.dados.palavra
import com.victormenegate.vitral.ligacao.Ligacao
import com.victormenegate.vitral.ligacao.NaoPareou
import com.victormenegate.vitral.ligacao.Rede
import com.victormenegate.vitral.ligacao.Vista
import java.io.File
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class LigacaoTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()
    private val pc = PcDeMentira()
    private val guarda = Guarda(app, pc::novaChave)
    private val ligacao by lazy { Ligacao(app, guarda, pc) }

    private fun pareado() = guarda.guardar(Pc("pc1", "Oficina", """{"id":"pc1"}""", "1.0.0"))

    private suspend fun ate(oque: String = "", cond: (Vista) -> Boolean): Vista = try {
        withTimeout(30.seconds) { ligacao.vista.first(cond) }
    } catch (demorou: Exception) {
        throw AssertionError("não chegou: $oque; está em ${ligacao.vista.value}", demorou)
    }

    /** O recado do celular que atende, esperando ele chegar. */
    private suspend fun recado(quantos: Int = 1, cond: (JSONObject) -> Boolean): JSONObject = withTimeout(30.seconds) {
        while (pc.recados.count(cond) < quantos) delay(10.milliseconds)
        pc.recados.filter(cond)[quantos - 1]
    }

    /** O computador que responde "feito" a tudo. */
    private fun fazTudo(chat: String? = null) {
        pc.aoReceber = { r -> if (r.palavra("t") == "acao") manda(JSONObject().put("t", "feito").put("n", r.palavra("n")).put("chat", chat)) }
    }

    @Test fun conecta_e_mostra_a_lista_na_ordem_do_computador() = runBlocking {
        pareado()
        ligacao.querer(Ligacao.TELA)
        ate("ligada") { it.rede == Rede.Ligada && it.pc?.versao == "9.9.9" }
        assertEquals(BuildConfig.VERSION_NAME, pc.ois.first().palavra("app"))
        assertTrue(pc.ois.first().isNull("segredo"))
        pc.manda(JSONObject().put("t", "ola").put("agora", System.currentTimeMillis() / 1000 + 90).put("secoes", JSONArray(listOf("Rodando", "Esperando você"))))
        pc.mandaLista(linha("a", "Velha", quando = 10), linha("b", "Nova", quando = 20), linha("c", "Roda", 0, 5, "tom" to "roda", "faz" to "Lendo"))
        val vista = ate("lista") { it.linhas.size == 3 && it.secoes.size == 2 }
        assertEquals(listOf("c", "b", "a"), vista.linhas.map { it.id })
        assertEquals(Tom.Roda, vista.linhas.first().tom)
        assertTrue("o relógio de lá está na frente", vista.relogio in 88..92)
        // Só o que mudou: uma sai, outra muda.
        pc.manda(JSONObject().put("t", "lista").put("fim", true).put("fora", JSONArray(listOf("a"))).put("chats", JSONArray(listOf(linha("c", "Acabou", 3, 30)))))
        assertEquals(listOf("Acabou", "Nova"), ate("a mudança") { it.linhas.size == 2 }.linhas.map { it.titulo })
    }

    @Test fun a_lista_guardada_aparece_antes_de_conectar() = runBlocking {
        pareado()
        guarda.gravarLista("pc1", JSONObject().put("chats", JSONArray(listOf(linha("a", "Guardada")))).put("ola", JSONObject().put("secoes", JSONArray(listOf("Rodando")))))
        pc.recusa = 0
        ligacao.querer(Ligacao.TELA)
        val vista = ate("sem achar") { it.rede == Rede.NaoAchei }
        assertEquals("Guardada", vista.linhas.single().titulo)
        // O computador ligou: a tentativa seguinte entra.
        pc.recusa = null
        ligacao.tentar()
        ate("ligada") { it.rede == Rede.Ligada }
        Unit
    }

    @Test fun a_conversa_junta_o_que_chega() = runBlocking {
        pareado()
        ligacao.querer(Ligacao.TELA)
        ate { it.rede == Rede.Ligada }
        ligacao.abrir("a")
        recado { it.palavra("t") == "abrir" && it.palavra("chat") == "a" }
        fun bloco(k: String, texto: String) = JSONObject().put("b", "resposta").put("k", k).put("texto", texto)
        pc.manda(
            JSONObject().put("t", "conversa").put("chat", "a").put("de", 0).put("antes", true).put("cabeca", JSONObject().put("titulo", "Frete"))
                .put("blocos", JSONArray(listOf(bloco("i0", "um"), bloco("i1", "dois")))),
        )
        val c = ate("os blocos") { it.conversa?.blocos?.size == 2 }.conversa!!
        assertEquals("Frete" to true, c.cabeca?.titulo to c.antes)
        pc.manda(JSONObject().put("t", "conversa").put("chat", "a").put("vivo", "Vou"))
        pc.manda(JSONObject().put("t", "conversa").put("chat", "a").put("mais", " olhar"))
        ate("o texto ao vivo") { it.conversa?.vivo == "Vou olhar" }
        pc.manda(JSONObject().put("t", "conversa").put("chat", "a").put("de", 1).put("vivo", "").put("blocos", JSONArray(listOf(bloco("i1", "dois!"), bloco("i2", "Vou olhar")))))
        val fim = ate("a resposta") { it.conversa?.blocos?.size == 3 }.conversa!!
        assertEquals("", fim.vivo)
        assertEquals(listOf("um", "dois!", "Vou olhar"), fim.blocos.map { (it as Bloco.Resposta).texto })
        // O que é de outra conversa não entra nesta.
        pc.manda(JSONObject().put("t", "conversa").put("chat", "z").put("de", 0).put("blocos", JSONArray()))
        pc.manda(JSONObject().put("t", "sumiu").put("chat", "a"))
        assertEquals("a", ate("sumiu") { it.conversa == null }.sumiu)
    }

    /** A conexão caiu antes da resposta: a mesma mensagem vai de novo, com o mesmo número. */
    @Test fun a_mensagem_sem_resposta_vai_de_novo_com_o_mesmo_numero() = runBlocking {
        pareado()
        pc.recusa = 0
        ligacao.querer(Ligacao.TELA)
        ate { it.rede == Rede.NaoAchei }
        ligacao.mandarMensagem("a", "Oi", emptyList())
        assertEquals("Oi", ate("na fila") { it.porMandar.size == 1 }.porMandar.single().texto)
        pc.recusa = null
        ligacao.tentar()
        val mandar = { r: JSONObject -> r.palavra("a") == "mandar" }
        val primeira = recado(cond = mandar)
        pc.cai()
        val segunda = recado(2, mandar)
        assertEquals(primeira.palavra("n"), segunda.palavra("n"))
        assertEquals("Oi", segunda.palavra("texto"))
        pc.manda(JSONObject().put("t", "feito").put("n", segunda.palavra("n")))
        ate("foi") { it.porMandar.isEmpty() }
        assertTrue(guarda.porMandar.isEmpty())
    }

    @Test fun a_conversa_nova_nasce_com_o_anexo() = runBlocking {
        pareado()
        fazTudo("nova1")
        var subiu: ByteArray? = null
        pc.aoPedir = { q, corpo ->
            if (q.palavra("q") == "subir") {
                subiu = corpo
                veio("""{"anexo":"do-celular/x/nota.pdf"}""")
            } else {
                null
            }
        }
        val arquivo = File(guarda.anexos, "copia").apply { writeText("conteúdo") }
        ligacao.querer(Ligacao.TELA)
        val n = ligacao.mandarMensagem("", "Leia isto", listOf(AnexoLocal(arquivo.path, "nota.pdf", false)), pasta = "/casa/loja", modelo = "opus")
        assertEquals("nova1", ate("nasceu") { n in it.nascidas }.nascidas[n])
        val acao = recado { it.palavra("a") == "nova" }
        assertEquals("/casa/loja" to "opus", acao.palavra("pasta") to acao.palavra("modelo"))
        assertEquals("do-celular/x/nota.pdf", acao.getJSONArray("anexos").getString(0))
        assertEquals("conteúdo", subiu?.decodeToString())
        ate { it.porMandar.isEmpty() }
        assertFalse("a cópia sai do celular depois de ir", arquivo.exists())
    }

    @Test fun o_que_o_computador_recusa_fica_com_o_motivo() = runBlocking {
        pareado()
        pc.aoPedir = { _, _ -> recusou("Sem espaço") }
        val arquivo = File(guarda.anexos, "copia2").apply { writeText("x") }
        ligacao.querer(Ligacao.TELA)
        val n = ligacao.mandarMensagem("a", "", listOf(AnexoLocal(arquivo.path, "x.txt", false)))
        assertEquals("Sem espaço", ate("o motivo") { v -> v.porMandar.any { it.erro != null } }.porMandar.single().erro)
        ligacao.desistir(n)
        ate("desistiu") { it.porMandar.isEmpty() }
        assertFalse(arquivo.exists())
    }

    /** Recusada, ela espera a pessoa; de novo, vai com o mesmo número e sobe os anexos outra vez. */
    @Test fun tentar_de_novo_sobe_os_anexos_outra_vez() = runBlocking {
        pareado()
        var subidas = 0
        pc.aoPedir = { _, _ -> veio("""{"anexo":"a${++subidas}"}""") }
        pc.aoReceber = { r -> if (r.palavra("a") == "mandar") manda(JSONObject().put("t", "feito").put("n", r.palavra("n")).put("erro", if (subidas == 1) "Só leitura" else null)) }
        val arquivo = File(guarda.anexos, "copia3").apply { writeText("x") }
        ligacao.querer(Ligacao.TELA)
        ate { it.rede == Rede.Ligada }
        val n = ligacao.mandarMensagem("a", "", listOf(AnexoLocal(arquivo.path, "x.txt", false)))
        assertEquals("a resposta escrita no aviso diz por que não foi", "Só leitura", ligacao.esperarASaida(n))
        ligacao.mandarDeNovo(n)
        val segunda = recado(2) { it.palavra("a") == "mandar" }
        assertEquals(n to "a2", segunda.palavra("n") to segunda.getJSONArray("anexos").getString(0))
        ate("foi") { it.porMandar.isEmpty() }
        assertNull(ligacao.esperarASaida(n))
    }

    @Test fun removido_no_computador_nada_fica_no_celular() = runBlocking {
        pareado()
        guarda.gravarLista("pc1", JSONObject().put("chats", JSONArray(listOf(linha("a", "Frete")))))
        guarda.gravarRascunho("a", "pela metade")
        val arquivo = File(guarda.anexos, "copia4").apply { writeText("x") }
        guarda.porMandar = listOf(PorMandar("n1", "pc1", "a", "Oi", listOf(AnexoLocal(arquivo.path, "x.txt", false)), erro = "Só leitura"))
        guarda.gravarConversa("pc1", "a", JSONObject().put("cabeca", JSONObject().put("titulo", "x")))
        ligacao.querer(Ligacao.TELA)
        ate { it.rede == Rede.Ligada }
        pc.recusa = Fim.NAO_AUTORIZADO
        pc.cai(Fim.REMOVIDO)
        val vista = ate("removido") { it.removidoDe != null }
        assertEquals("Oficina", vista.removidoDe)
        assertNull(vista.pc)
        assertTrue(guarda.pcs.isEmpty() && guarda.conversa("pc1", "a") == null)
        assertTrue("nem o que ia para ele", guarda.porMandar.isEmpty() && guarda.rascunho("a").isEmpty() && !arquivo.exists())
    }

    @Test fun o_vitral_que_fecha_avisa_e_a_volta_e_sozinha() = runBlocking {
        pareado()
        ligacao.querer(Ligacao.TELA)
        ate { it.rede == Rede.Ligada }
        pc.recusa = 0
        pc.cai(Fim.DESLIGADO)
        ate("fechado") { it.rede == Rede.Fechado }
        // A tentativa que não acha ninguém não esquece que ele disse que ia fechar.
        val tentativas = pc.ois.size
        ligacao.tentar()
        withTimeout(30.seconds) { while (pc.ois.size == tentativas) delay(10.milliseconds) }
        ate("ainda fechado") { it.rede == Rede.Fechado }
        pc.recusa = null
        ate("voltou") { it.rede == Rede.Ligada }
        Unit
    }

    @Test fun sem_internet_a_tela_diz_na_hora_e_a_conexao_aguenta() = runBlocking {
        pareado()
        ligacao.querer(Ligacao.TELA)
        ate { it.rede == Rede.Ligada }
        val redes = app.getSystemService(ConnectivityManager::class.java)
        val avisos = shadowOf(redes).networkCallbacks.toList()
        val era = redes.activeNetwork!!
        shadowOf(redes).setNetworkCapabilities(era, null)
        avisos.forEach { it.onLost(era) }
        ate("sem internet") { it.rede == Rede.SemInternet }
        avisos.forEach { it.onAvailable(era) }
        ate("de volta") { it.rede == Rede.Ligada }
        assertEquals("é a mesma conexão", 1, pc.ois.size)
    }

    @Test fun pareia_com_o_codigo_e_volta_ao_de_antes_se_nao_der() = runBlocking {
        assertNull(ate { it.carregada }.pc)
        ligacao.querer(Ligacao.TELA)
        assertEquals(NaoPareou.CodigoErrado, ligacao.parear("https://exemplo.com"))
        pc.recusa = Fim.CONVITE_INVALIDO
        assertEquals(NaoPareou.CodigoVencido, ligacao.parear("vitral:pc1"))
        pc.recusa = 0
        assertEquals(NaoPareou.NaoAchei, ligacao.parear("vitral:pc1"))
        assertTrue(guarda.pcs.isEmpty())
        pc.recusa = null
        assertNull(ligacao.parear("vitral:pc1"))
        assertEquals("s", pc.ois.last().palavra("segredo"))
        assertEquals("Oficina", ate("o nome veio") { it.rede == Rede.Ligada && it.pc?.nome == "Oficina" }.pc?.nome)
        // Outro código, que não deu: o computador de antes continua.
        pc.recusa = Fim.CONVITE_INVALIDO
        assertEquals(NaoPareou.CodigoVencido, ligacao.parear("vitral:pc2"))
        pc.recusa = null
        assertEquals("pc1", ate("voltou") { it.rede == Rede.Ligada }.pc?.id)
    }

    @Test fun a_acao_volta_com_o_erro_do_computador() = runBlocking {
        pareado()
        ligacao.querer(Ligacao.TELA)
        ate { it.rede == Rede.Ligada }
        pc.aoReceber = { r -> if (r.palavra("t") == "acao") manda(JSONObject().put("t", "feito").put("n", r.palavra("n")).put("erro", "Esse pedido já foi respondido.")) }
        assertEquals("Esse pedido já foi respondido.", ligacao.fazer("a", "permitir", "pedido" to "p1", "sempre" to true))
        val acao = recado { it.palavra("a") == "permitir" }
        assertEquals("p1" to true, acao.palavra("pedido") to acao.getBoolean("sempre"))
        pc.recusa = 0
        pc.cai()
        ate { it.rede == Rede.NaoAchei }
        assertNotNull("sem conexão, a ação diz", ligacao.fazer("a", "parar"))
    }

    /** O que foi lido e escrito volta igual depois de o app fechar. */
    @Test fun a_conversa_guardada_abre_sem_o_computador() = runBlocking {
        pareado()
        ligacao.querer(Ligacao.TELA)
        ate { it.rede == Rede.Ligada }
        ligacao.abrir("a")
        recado { it.palavra("t") == "abrir" }
        pc.manda(JSONObject().put("t", "conversa").put("chat", "a").put("de", 0).put("cabeca", JSONObject().put("titulo", "Frete")).put("blocos", JSONArray(listOf(JSONObject().put("b", "resposta").put("k", "i0").put("texto", "Pronto")))))
        ate { it.conversa?.blocos?.size == 1 }
        ligacao.fechar()
        ate { it.conversa == null }
        pc.recusa = 0
        pc.cai()
        val outra = Ligacao(app, Guarda(app, pc::novaChave), pc)
        outra.abrir("a")
        val aberta = withTimeout(30.seconds) { outra.vista.first { it.conversa?.blocos?.size == 1 } }.conversa!!
        assertEquals("Frete" to true, aberta.cabeca?.titulo to aberta.guardada)
    }
}
