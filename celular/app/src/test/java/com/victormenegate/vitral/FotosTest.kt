package com.victormenegate.vitral

import android.app.Application
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.unit.dp
import androidx.test.core.app.ApplicationProvider
import com.github.takahirom.roborazzi.captureRoboImage
import com.victormenegate.vitral.PcDeMentira.Companion.linha
import com.victormenegate.vitral.PcDeMentira.Companion.veio
import com.victormenegate.vitral.dados.Avisar
import com.victormenegate.vitral.dados.Conversa
import com.victormenegate.vitral.dados.Guarda
import com.victormenegate.vitral.dados.Linha
import com.victormenegate.vitral.dados.Pc
import com.victormenegate.vitral.dados.Pedido
import com.victormenegate.vitral.dados.PorMandar
import com.victormenegate.vitral.ligacao.Ligacao
import com.victormenegate.vitral.ligacao.Rede
import com.victormenegate.vitral.ligacao.Vista
import com.victormenegate.vitral.tela.Ajustes
import com.victormenegate.vitral.tela.ConteudoDoPedido
import com.victormenegate.vitral.tela.Cores
import com.victormenegate.vitral.tela.Imagens
import com.victormenegate.vitral.tela.Lista
import com.victormenegate.vitral.tela.LocalCores
import com.victormenegate.vitral.tela.LocalImagens
import com.victormenegate.vitral.tela.Nova
import com.victormenegate.vitral.tela.Parear
import com.victormenegate.vitral.tela.TelaDaConversa
import com.victormenegate.vitral.tela.Tema
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Fotografa as telas sem celular nenhum: as imagens saem em `app/build/fotos`. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "pt-rBR-w411dp-h891dp-xhdpi", application = Application::class)
class FotosTest {
    @get:Rule val tela = createComposeRule()

    private val app = ApplicationProvider.getApplicationContext<Application>()
    private val pc = PcDeMentira()
    private val guarda = Guarda(app, pc::novaChave)
    private val ligacao = Ligacao(app, guarda, pc)
    private val imagens = Imagens(ligacao)
    private val agora = System.currentTimeMillis() / 1000
    private val secoes = listOf("Rodando", "Esperando você", "Fixadas", "Hoje", "Esta semana", "Mais antigas")

    private fun foto(nome: String, depoisMs: Long = 900, conteudo: @Composable () -> Unit) {
        tela.mainClock.autoAdvance = false
        tela.setContent {
            Tema(Cores()) {
                CompositionLocalProvider(LocalImagens provides imagens) { Box(Modifier.fillMaxSize().background(LocalCores.current.fundo)) { conteudo() } }
            }
        }
        denovo(nome, depoisMs)
    }

    private fun denovo(nome: String, depoisMs: Long = 500) {
        tela.mainClock.advanceTimeBy(depoisMs)
        // O que vem do computador de mentira chega por outra linha.
        Thread.sleep(250)
        tela.mainClock.advanceTimeBy(300)
        tela.waitForIdle()
        tela.onRoot().captureRoboImage("build/fotos/$nome.png")
    }

    private fun vista(vararg linhas: JSONObject) = Vista(
        carregada = true,
        pcs = listOf(Pc("pc1", "Oficina", "{}", BuildConfig.VERSION_NAME)),
        pc = Pc("pc1", "Oficina", "{}", BuildConfig.VERSION_NAME),
        rede = Rede.Ligada,
        secoes = secoes,
        linhas = linhas.map(Linha::de),
        comLista = true,
    )

    private val conversas = arrayOf(
        linha("c1", "Cupom de desconto no carrinho", 0, agora - 40, "tom" to "roda", "faz" to "Rodando os testes do carrinho"),
        linha("c2", "Frete grátis acima de R$ 200", 1, agora - 14 * 60, "tom" to "pedido", "estado" to "Permissão", "faz" to "Compilar o site"),
        linha("c3", "Página do produto abre devagar no celular", 1, agora - 38 * 60, "tom" to "nova"),
        linha("c4", "Migrar o banco para a versão nova", 1, agora - 50 * 60, "tom" to "erro", "estado" to "Falhou", "faz" to "O limite de uso acabou"),
        linha("c5", "Entrar com a Apple", 2, agora - 2 * 3600, "fixada" to true),
        linha("c6", "Exportar os pedidos em CSV", 3, agora - 5 * 3600),
        linha("c7", "Modo escuro do site e das páginas de categoria", 3, agora - 9 * 3600),
        linha("c8", "Avisos de pedido enviado", 4, agora - 86_400),
        linha("c9", "SEO das categorias", 4, agora - 2 * 86_400),
        linha("c10", "Atualizar as dependências", 4, agora - 4 * 86_400),
        linha("c11", "Ideias para a página inicial", 5, agora - 60L * 86_400),
    )

    @Test fun lista() = foto("lista") { Lista(vista(*conversas), ligacao, {}, {}, {}) }

    @Test fun lista_sem_o_computador() = foto("lista-sem-pc", 2500) {
        Lista(vista(*conversas).copy(rede = Rede.NaoAchei, pc = Pc("pc1", "Oficina", "{}", "99.0.0")), ligacao, {}, {}, {})
    }

    @Test fun parear() = foto("parear") { Parear(ligacao, null) {} }

    @Test fun ajustes() = foto("ajustes") {
        val dois = listOf(Pc("pc1", "Oficina", "{}", "1.0"), Pc("pc2", "Casa", "{}", "1.0"))
        Ajustes(vista().copy(pcs = dois, avisar = Avisar.NaHora), ligacao, {}, {})
    }

    private fun bloco(tipo: String, k: String, vararg mais: Pair<String, Any?>) = JSONObject().put("b", tipo).put("k", k).also { mais.forEach { (n, v) -> it.put(n, v) } }

    private val cabeca = JSONObject().put("titulo", "Cupom de desconto no carrinho").put("agente", "claude").put("nome", "Claude").put("modelo", "Opus")
        .put("esforco", "Alto").put("modo", "Automático").put("pasta", "loja")

    private val resposta = """
        O cupom já funciona. As regras ficam em `loja/cupons.py`, e o carrinho as aplica em `total()`:

        - **Porcentagem ou valor fixo**, nunca abaixo de zero.
        - **Validade e limite de usos**: vencido ou esgotado, levanta `CupomInvalido`.

        O coração dele:

        ```python
        def aplicar(subtotal, cupom):
            if cupom.vence < date.today():
                raise CupomInvalido("Esse cupom venceu.")
            return max(subtotal - cupom.valor, Decimal("0"))
        ```

        | Caso | Antes | Agora |
        | --- | --- | ---: |
        | 10% em R$ 200 | R$ 200 | R$ 180 |
        | Vencido | erro 500 | aviso no campo |

        Os 8 testes passam. Quer que o cupom valha também para produto em promoção?
    """.trimIndent()

    private fun conversa(vararg blocos: JSONObject, cabeca: JSONObject = this.cabeca, vivo: String = "") = Conversa("c1").com(
        JSONObject().put("de", 0).put("cabeca", cabeca).put("blocos", JSONArray(blocos.toList())).put("vivo", vivo),
    )

    private fun naTela(nome: String, conversa: Conversa, porMandar: List<PorMandar> = emptyList(), rede: Rede = Rede.Ligada) = foto(nome) {
        TelaDaConversa("c1", null, vista(*conversas).copy(conversa = conversa, porMandar = porMandar, rede = rede), guarda, ligacao, true) {}
    }

    private val pergunta = bloco(
        "voce", "i0", "i" to 0, "em" to agora - 600,
        "texto" to "Põe cupom de desconto no carrinho. Pode ser porcentagem ou valor fixo, vence numa data e tem limite de usos. O erro aparece ao lado do campo.",
    )
    private val trabalho = bloco(
        "trabalho", "t1", "de" to 1, "ate" to 14, "texto" to "Trabalhou 6 min · 13 comandos · pytest falhou 2×, passou · editou 4 arquivos",
        "vermelhos" to JSONArray(listOf(JSONArray(listOf(39, 48)))),
        "arquivos" to JSONArray(
            listOf(
                JSONObject().put("nome", "cupons.py").put("mais", 26).put("novo", true),
                JSONObject().put("nome", "carrinho.py").put("mais", 6).put("menos", 1),
                JSONObject().put("nome", "finalizar.html").put("mais", 9).put("menos", 2),
                JSONObject().put("nome", "teste_cupons.py").put("mais", 48).put("novo", true),
            ),
        ),
    )

    @Test fun conversa_parada() = naTela("conversa", conversa(pergunta, trabalho, bloco("resposta", "i14", "texto" to resposta, "em" to agora - 60, "fim" to true)))

    @Test fun conversa_rodando() = naTela(
        "conversa-rodando",
        conversa(
            bloco("dia", "d0", "texto" to "Hoje"),
            pergunta,
            bloco("trabalho", "t1", "de" to 1, "ate" to 14, "texto" to "Rodando os testes do carrinho", "vivo" to true),
            cabeca = JSONObject(cabeca.toString()).put("estado", JSONObject().put("tipo", "roda").put("desde", agora - 73).put("faz", "Escrevendo a resposta"))
                .put("fila", JSONArray(listOf(JSONObject().put("i", 0).put("texto", "Depois, atualiza a documentação").put("anexos", 0)))),
            vivo = "Os testes do carrinho passaram. Falta conferir o erro",
        ),
        listOf(PorMandar("n1", "pc1", "c1", "E mostra quanto a pessoa economizou")),
    )

    /** Antes do primeiro passo, só a linha diz o que ela faz. */
    @Test fun conversa_pensando() = naTela(
        "conversa-pensando",
        conversa(pergunta, cabeca = JSONObject(cabeca.toString()).put("estado", JSONObject().put("tipo", "roda").put("desde", agora - 3).put("faz", "Pensando")).put("entra", true)),
    )

    @Test fun conversa_com_erro() = naTela(
        "conversa-erro",
        conversa(
            pergunta,
            bloco("erro", "e1", "titulo" to "O limite de uso acabou", "texto" to "Volta às 21:00. A conversa continua de onde parou.", "cru" to "429 rate_limit_error"),
            bloco("nota", "n2", "texto" to "Codex"),
            cabeca = JSONObject(cabeca.toString()).put("estado", JSONObject().put("tipo", "agendada").put("quando", agora + 3600)),
        ),
        listOf(PorMandar("n1", "pc1", "c1", "Pode seguir com o Codex", erro = "O Vitral está aberto só para leitura no computador.")),
        Rede.SemInternet,
    )

    private fun pedido(nome: String, pedido: JSONObject, quantos: Int = 1) = foto(nome) {
        Box(Modifier.fillMaxSize().padding(8.dp), Alignment.BottomCenter) { ConteudoDoPedido(Pedido.de(pedido), quantos, false) { _, _ -> } }
    }

    private fun permissao(titulo: String, motivo: String?) =
        JSONObject().put("id", "p").put("tipo", "permissao").put("titulo", titulo).put("motivo", motivo).put("negar", "Negar").put("permitir", "Permitir")

    @Test fun pedido_de_comando() = pedido(
        "pedido-comando",
        permissao("Rodar um comando", "Compila o site para conferir o carrinho").put("comando", "make site && make conferir CARRINHO=1").put("sempre", "make site"),
        3,
    )

    @Test fun pedido_perigoso() = pedido(
        "pedido-perigoso",
        permissao("Rodar um comando", "Limpa a pasta antes de compilar").put("perigoso", true)
            .put("comando", "rm -rf dist && make site").put("vermelhos", JSONArray(listOf(JSONArray(listOf(0, 11))))),
    )

    @Test fun pedido_de_edicao() = pedido(
        "pedido-edicao",
        permissao("Editar carrinho.py", null).put("fora", true).put(
            "linhas",
            JSONArray(
                listOf(
                    JSONArray(listOf(" ", "def total(self):")),
                    JSONArray(listOf("-", "    return self.subtotal")),
                    JSONArray(listOf("+", "    if self.cupom:")),
                    JSONArray(listOf("+", "        return aplicar(self.subtotal, self.cupom)")),
                    JSONArray(listOf("+", "    return self.subtotal")),
                    JSONArray(listOf("~", "12 linhas iguais")),
                ),
            ),
        ),
    )

    @Test fun plano() = pedido(
        "pedido-plano",
        JSONObject().put("id", "p").put("tipo", "plano").put("titulo", "Cupons no carrinho").put("depois", "Automático")
            .put("texto", "1. Criar `cupons.py` com as regras.\n2. Aplicar no `total()` do carrinho.\n3. Mostrar o erro ao lado do campo.\n\n**Não** mexe no frete nem no pagamento."),
    )

    @Test fun pergunta() {
        val opcoes = listOf(
            JSONObject().put("rotulo", "Sim, soma os dois").put("descricao", "O cliente paga menos nos dois casos"),
            JSONObject().put("rotulo", "Não").put("descricao", "O produto em promoção ignora o cupom"),
        )
        val questao = JSONObject().put("texto", "O cupom vale para produto em promoção?").put("cabecalho", "Promoção").put("opcoes", JSONArray(opcoes))
        pedido("pedido-pergunta", JSONObject().put("id", "p").put("tipo", "pergunta").put("titulo", "Pergunta").put("perguntas", JSONArray(listOf(questao))))
        // Com o relógio parado para a foto, o toque não anda: a ação dele, sim.
        tela.onNodeWithText("Não").performSemanticsAction(SemanticsActions.OnClick)
        denovo("pedido-pergunta-marcada")
    }

    @Test fun nova() {
        pc.aoPedir = { _, _ ->
            veio(
                """{"pastas":[{"caminho":"/casa/loja","nome":"loja","onde":"~/loja"}],"agentes":[{"agente":"claude","nome":"Claude","modelos":[
                {"valor":"opus","nome":"Opus","versao":"5.6","descricao":"O mais capaz","marcado":true},{"valor":"sonnet","nome":"Sonnet","versao":"5.6"}]}],"agente":"claude","modelo":"Opus"}""",
            )
        }
        guarda.guardar(Pc("pc1", "Oficina", """{"id":"pc1"}""", "1.0"))
        ligacao.querer(Ligacao.TELA)
        Thread.sleep(500)
        foto("nova") { Nova(vista(), guarda, ligacao, {}, {}) }
    }
}
