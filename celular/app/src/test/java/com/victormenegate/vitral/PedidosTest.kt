package com.victormenegate.vitral

import android.app.Application
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsNotSelected
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.StateRestorationTester
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.test.core.app.ApplicationProvider
import com.victormenegate.vitral.PcDeMentira.Companion.veio
import com.victormenegate.vitral.dados.Guarda
import com.victormenegate.vitral.dados.Pc
import com.victormenegate.vitral.dados.Pedido
import com.victormenegate.vitral.dados.PorMandar
import com.victormenegate.vitral.ligacao.Ligacao
import com.victormenegate.vitral.ligacao.Rede
import com.victormenegate.vitral.ligacao.Vista
import com.victormenegate.vitral.tela.CartaoDoPedido
import com.victormenegate.vitral.tela.ConfirmarConvite
import com.victormenegate.vitral.tela.ConteudoDoPedido
import com.victormenegate.vitral.tela.Cores
import com.victormenegate.vitral.tela.Nova
import com.victormenegate.vitral.tela.TelaDaConversa
import com.victormenegate.vitral.tela.Tema
import java.time.Duration
import java.util.concurrent.CountDownLatch
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowSystemClock

/** Folgado: a máquina que publica compila o APK e testa no mesmo processador. */
private const val PRAZO = 30_000L

/** O que cada botão manda ao computador. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "pt-rBR-w411dp-h891dp-xhdpi", application = Application::class)
class PedidosTest {
    /** Quanto as animações do Android duram: 0 é tê-las desligado na acessibilidade. */
    private val animacoes = object : MotionDurationScale {
        override var scaleFactor = 1f
    }

    @get:Rule val tela = createComposeRule(animacoes)
    private val respostas = mutableListOf<String>()

    private fun mostra(pedido: JSONObject) = tela.setContent {
        Tema(Cores()) {
            Box(Modifier.fillMaxSize(), Alignment.BottomCenter) {
                ConteudoDoPedido(Pedido.de(pedido.put("id", "p")), 1, false) { acao, campos -> respostas += JSONObject().put("a", acao).also { r -> campos.forEach { (n, v) -> r.put(n, v) } }.toString() }
            }
        }
    }

    private fun permissao() = JSONObject().put("tipo", "permissao").put("titulo", "Rodar um comando").put("comando", "make site").put("negar", "Negar").put("permitir", "Permitir")

    @Test fun permitir_negar_e_sempre() {
        mostra(permissao().put("sempre", "make"))
        listOf("Permitir", "Negar", "Permitir sempre make").forEach { tela.onNodeWithText(it).performClick() }
        assertEquals(listOf("""{"a":"permitir"}""", """{"a":"negar"}""", """{"a":"permitir","sempre":true}"""), respostas)
    }

    @Test fun o_perigoso_so_segurando() {
        mostra(permissao().put("perigoso", true))
        tela.onNodeWithText("Permitir").performTouchInput {
            down(center)
            advanceEventTime(300)
            up()
        }
        tela.waitForIdle()
        assertTrue("um toque não permite", respostas.isEmpty())
        tela.onNodeWithText("Permitir").performTouchInput {
            down(center)
            advanceEventTime(1_000)
            up()
        }
        tela.waitForIdle()
        assertEquals(listOf("""{"a":"permitir"}"""), respostas)
    }

    @Test fun sem_animacoes_o_perigoso_ainda_pede_para_segurar() {
        animacoes.scaleFactor = 0f
        mostra(permissao().put("perigoso", true))
        tela.onNodeWithText("Permitir").performTouchInput {
            down(center)
            advanceEventTime(300)
            up()
        }
        tela.waitForIdle()
        assertTrue("um toque não permite", respostas.isEmpty())
    }

    /** O segundo toque de quem tocou duas vezes cai no pedido que veio depois. */
    @Test fun o_pedido_que_acabou_de_aparecer_nao_vale_no_mesmo_toque() {
        val app = ApplicationProvider.getApplicationContext<Application>()
        val pc = PcDeMentira()
        val guarda = Guarda(app, pc::novaChave).apply { guardar(Pc("pc1", "Oficina", """{"id":"pc1"}""", "1.0.0")) }
        val ligacao = Ligacao(app, guarda, pc).also { it.querer(Ligacao.TELA) }
        runBlocking { withTimeout(PRAZO) { ligacao.vista.first { it.rede == Rede.Ligada } } }
        fun permitidos() = pc.recados.filter { it.optString("a") == "permitir" }.map { it.getString("pedido") }
        var qual by mutableStateOf("p1")
        tela.setContent { Tema(Cores()) { CartaoDoPedido(Pedido.de(permissao().put("id", qual)), 2, "a", ligacao) } }
        ShadowSystemClock.advanceBy(Duration.ofMillis(600))
        tela.onNodeWithText("Permitir").performClick()
        tela.waitUntil(PRAZO) { permitidos() == listOf("p1") }
        qual = "p2"
        tela.waitForIdle()
        tela.onNodeWithText("Permitir").performClick()
        tela.waitForIdle()
        ShadowSystemClock.advanceBy(Duration.ofMillis(600))
        tela.onNodeWithText("Permitir").performClick()
        tela.waitUntil(PRAZO) { permitidos().size == 2 }
        assertEquals(listOf("p1", "p2"), permitidos())
    }

    @Test fun sair_da_conversa_e_voltar_nao_apaga_a_resposta() {
        val volta = StateRestorationTester(tela)
        val pedido = pergunta(true).put("id", "p")
        volta.setContent {
            Tema(Cores()) { ConteudoDoPedido(Pedido.de(pedido), 1, false) { acao, campos -> respostas += acao + campos.joinToString { it.second.toString() } } }
        }
        tela.onNodeWithText("Não").performClick()
        tela.onNodeWithText("Outra").performTextInput("Só no Natal")
        volta.emulateSavedInstanceStateRestore()
        tela.onNodeWithText("Não").assertIsOn()
        tela.onNodeWithText("Responder").performClick()
        assertEquals(listOf("""pergunta[["Vale na promoção?","Não, Só no Natal"]]"""), respostas)
    }

    /** Sem escolha, quem decide o modelo é o computador: mandar o marcado trocaria o padrão de lá. */
    @Test fun a_conversa_nova_so_leva_o_modelo_que_se_escolheu() {
        val app = ApplicationProvider.getApplicationContext<Application>()
        val pc = PcDeMentira()
        pc.aoPedir = { _, _ ->
            veio(
                """{"pastas":[{"caminho":"/casa/loja","nome":"loja","onde":"~/loja"}],"agente":"claude","modelo":"Padrão","agentes":[{"agente":"claude","nome":"Claude",
                "modelos":[{"valor":"opus","nome":"Opus","marcado":true},{"valor":"sonnet","nome":"Sonnet"}]}]}""",
            )
        }
        val guarda = Guarda(app, pc::novaChave).apply { guardar(Pc("pc1", "Oficina", """{"id":"pc1"}""", "1.0.0")) }
        val ligacao = Ligacao(app, guarda, pc).also { it.querer(Ligacao.TELA) }
        val ligada = runBlocking { withTimeout(PRAZO) { ligacao.vista.first { it.rede == Rede.Ligada } } }
        fun novas() = pc.recados.filter { it.optString("a") == "nova" }
        tela.setContent { Tema(Cores()) { Nova(ligada, guarda, ligacao, {}) {} } }
        tela.waitUntil(PRAZO) { tela.onAllNodesWithText("Padrão").fetchSemanticsNodes().isNotEmpty() }
        tela.onNode(hasSetTextAction()).assertIsFocused()
        tela.onNodeWithText("Mensagem").performTextInput("Primeira")
        tela.onNodeWithContentDescription("Enviar").performClick()
        tela.waitUntil(PRAZO) { novas().size == 1 }
        tela.onNodeWithText("Padrão").performClick()
        tela.waitForIdle()
        tela.onNodeWithText("Sonnet").performClick()
        tela.waitForIdle()
        tela.onNodeWithText("Mensagem").performTextInput("Segunda")
        tela.onNodeWithContentDescription("Enviar").performClick()
        // O mesmo recado repete até ter resposta: o que importa é o que cada um leva.
        runBlocking { withTimeout(PRAZO) { ligacao.vista.first { v -> v.porMandar.size == 2 } } }
        assertEquals(listOf(null, "sonnet"), ligacao.vista.value.porMandar.map { it.modelo })
        assertTrue(novas().first().isNull("modelo") && novas().first().getString("pasta") == "/casa/loja")
    }

    /** A tela da conversa que nasce pode aparecer antes de a mensagem entrar na fila, ou já depois de ela sair. */
    @Test fun so_volta_para_a_lista_quem_apagou_a_primeira_mensagem() {
        val app = ApplicationProvider.getApplicationContext<Application>()
        val pc = PcDeMentira()
        val guarda = Guarda(app, pc::novaChave)
        val ligacao = Ligacao(app, guarda, pc)
        fun fila(n: String) = listOf(PorMandar(n, "pc1", "", "Primeira", emptyList(), false, null, null))
        val vazia = Vista(carregada = true, rede = Rede.Ligada)
        var numero by mutableStateOf("1")
        var vista by mutableStateOf(vazia)
        var voltas = 0
        fun depois(ms: Long): Int {
            tela.waitForIdle()
            tela.mainClock.advanceTimeBy(ms)
            return voltas
        }
        tela.setContent { Tema(Cores()) { key(numero) { TelaDaConversa(null, numero, vista, guarda, ligacao, true) { voltas++ } } } }
        assertEquals("ainda a caminho da fila", 0, depois(1_000))
        vista = vazia.copy(porMandar = fila("1"))
        assertEquals("na fila", 0, depois(10_000))
        tela.onNodeWithText("Primeira").assertExists()
        vista = vazia.copy(nascidas = mapOf("1" to "c1", "2" to "c2"))
        assertEquals("chegou lá", 0, depois(10_000))
        tela.onNodeWithText("Primeira").assertExists()
        numero = "2"
        assertEquals("já tinha chegado quando a tela apareceu", 0, depois(10_000))
        vista = vazia.copy(porMandar = fila("3"))
        numero = "3"
        assertEquals(0, depois(1_000))
        vista = vazia
        assertEquals("apagada: volta na hora", 1, depois(100))
        numero = "4"
        assertEquals("a que ninguém conhece não fica para sempre", 2, depois(10_000))
    }

    /** Um link que chega com outro código na tela não pega carona no toque dado nele. */
    @Test fun outro_convite_tambem_espera_o_toque() {
        val app = ApplicationProvider.getApplicationContext<Application>()
        val pc = PcDeMentira()
        val guarda = Guarda(app, pc::novaChave)
        val ligacao = Ligacao(app, guarda, pc)
        val solta = CountDownLatch(1)
        var chegou by mutableStateOf("vitral:pc1")
        var entrou = 0
        tela.setContent { Tema(Cores()) { ConfirmarConvite(ligacao, chegou, { entrou += 1 }) {} } }
        chegou = "vitral:pc2"
        tela.waitForIdle()
        assertTrue("ninguém tocou em nada", pc.ois.isEmpty())
        pc.aoConectar = { solta.await() }
        tela.onNodeWithText("Conectar").performClick()
        tela.waitForIdle()
        tela.waitUntil(PRAZO) { pc.ois.size == 1 }
        // Com o segundo já indo, o terceiro fica de fora.
        chegou = "vitral:pc3"
        tela.waitForIdle()
        solta.countDown()
        tela.waitUntil(PRAZO) { entrou == 1 }
        assertEquals(listOf("pc2"), guarda.pcs.map { it.id })
        assertEquals(1, pc.ois.size)
    }

    private fun pergunta(varias: Boolean) = JSONObject().put("tipo", "pergunta").put("titulo", "Pergunta").put(
        "perguntas",
        JSONArray(
            listOf(
                JSONObject().put("texto", "Vale na promoção?").put("varias", varias)
                    .put("opcoes", JSONArray(listOf(JSONObject().put("rotulo", "Sim"), JSONObject().put("rotulo", "Não")))),
            ),
        ),
    )

    @Test fun uma_resposta_so_troca_a_marcada() {
        mostra(pergunta(false))
        tela.onNodeWithText("Responder").assertIsNotEnabled()
        tela.onNodeWithText("Sim").performClick()
        tela.onNodeWithText("Não").performClick().assertIsSelected()
        tela.onNodeWithText("Sim").assertIsNotSelected()
        tela.onNodeWithText("Outra").performTextInput("Só no Natal")
        tela.onNodeWithText("Não").assertIsNotSelected()
        tela.onNodeWithText("Responder").performClick()
        assertEquals(listOf("""{"a":"pergunta","respostas":[["Vale na promoção?","Só no Natal"]]}"""), respostas)
    }

    @Test fun varias_respostas_vao_juntas() {
        mostra(pergunta(true))
        listOf("Não", "Sim", "Responder").forEach { tela.onNodeWithText(it).performClick() }
        assertEquals(listOf("""{"a":"pergunta","respostas":[["Vale na promoção?","Sim, Não"]]}"""), respostas)
    }

    @Test fun recusar_o_plano_leva_o_que_mudar() {
        mostra(JSONObject().put("tipo", "plano").put("titulo", "O plano").put("texto", "1. Fazer"))
        tela.onNodeWithText("Recusar").performClick()
        tela.onNodeWithText("O que mudar? (opcional)").performTextInput("Sem mexer no frete")
        tela.onNodeWithText("Recusar").performClick()
        assertEquals(listOf("""{"a":"negar","texto":"Sem mexer no frete"}"""), respostas)
    }
}
