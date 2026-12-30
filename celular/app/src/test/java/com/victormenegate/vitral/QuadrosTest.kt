package com.victormenegate.vitral

import android.app.Application
import androidx.compose.ui.text.style.TextAlign
import com.victormenegate.vitral.PcDeMentira.Companion.linha
import com.victormenegate.vitral.aviso.Novidades
import com.victormenegate.vitral.dados.Bloco
import com.victormenegate.vitral.dados.Conversa
import com.victormenegate.vitral.dados.Linha
import com.victormenegate.vitral.dados.Pc
import com.victormenegate.vitral.dados.Pedido
import com.victormenegate.vitral.ligacao.Vista
import com.victormenegate.vitral.tela.Cores
import com.victormenegate.vitral.tela.Parte
import com.victormenegate.vitral.tela.cronometro
import com.victormenegate.vitral.tela.maisNova
import com.victormenegate.vitral.tela.partesDe
import com.victormenegate.vitral.tela.realce
import com.victormenegate.vitral.tela.versaoNova
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** O que se lê do computador e o que se faz disso. (O Robolectric é pelo `org.json` de verdade.) */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class QuadrosTest {
    private fun conversa(vararg blocos: String) = JSONObject().put("de", 0).put("blocos", JSONArray(blocos.map(::JSONObject)))

    /** O computador diz "do terceiro em diante": o bloco que este app não conhece ocupa o lugar dele. */
    @Test fun o_bloco_desconhecido_guarda_o_lugar() {
        val c = Conversa("a").com(conversa("""{"b":"resposta","k":"1","texto":"um"}""", """{"b":"holograma","k":"2"}""", """{"b":"resposta","k":"3","texto":"três"}"""))
        assertEquals(3, c.blocos.size)
        assertEquals(Bloco.Nota("2", ""), c.blocos[1])
        val depois = c.com(JSONObject().put("de", 2).put("blocos", JSONArray(listOf(JSONObject("""{"b":"resposta","k":"3","texto":"outro"}""")))))
        assertEquals(listOf("1", "2", "3"), depois.blocos.map { it.chave })
        assertEquals("outro", (depois.blocos[2] as Bloco.Resposta).texto)
    }

    @Test fun o_que_falta_num_quadro_nao_quebra() {
        assertEquals("", Linha.de(JSONObject()).titulo)
        val pedido = Pedido.de(JSONObject("""{"id":"p","tipo":"novidade","motivo":null}"""))
        assertEquals(Pedido.Tipo.Permissao, pedido.tipo)
        assertNull(pedido.motivo)
        assertTrue(Conversa("a").com(JSONObject()).blocos.isEmpty())
    }

    @Test fun os_trechos_perigosos_vem_em_letras() {
        val pedido = Pedido.de(JSONObject("""{"id":"p","comando":"rm -rf dist","vermelhos":[[0,6]],"linhas":[["+","a"],["-","b"]]}"""))
        assertEquals("rm -rf", pedido.comando!!.substring(pedido.vermelhos.single()))
        assertEquals(listOf("+" to "a", "-" to "b"), pedido.linhas)
    }

    /** A mesma coisa não avisa duas vezes, a nova avisa, e a resolvida some da barra. */
    @Test fun so_o_que_e_novo_avisa() {
        fun lista(vararg l: JSONObject) = l.map(Linha::de)
        val primeira = Novidades(lista(linha("a", "A", quando = 5, mais = arrayOf("tom" to "nova")), linha("b", "B", mais = arrayOf("tom" to "roda")), linha("c", "C")), emptyMap())
        assertEquals(listOf("a"), primeira.novas.map { it.id })
        val igual = Novidades(lista(linha("a", "A", quando = 5, mais = arrayOf("tom" to "nova"))), primeira.marcas)
        assertTrue(igual.novas.isEmpty() && igual.resolvidas.isEmpty())
        val outra = Novidades(lista(linha("a", "A", quando = 9, mais = arrayOf("tom" to "nova"))), primeira.marcas)
        assertEquals(1, outra.novas.size)
        val pedido = arrayOf("tom" to "pedido", "pedido" to JSONObject().put("id", "p1"))
        val pede = Novidades(lista(linha("a", "A", quando = 9, mais = pedido)), outra.marcas)
        assertEquals("pedido:p1", pede.marcas["a"])
        assertEquals(1, pede.novas.size)
        assertEquals(setOf("a"), Novidades(lista(linha("a", "A")), pede.marcas).resolvidas)
    }

    @Test fun o_markdown_vira_partes() {
        val partes = partesDe("# Título\n\nUm `código` e um [link](https://exemplo.com) e [outro](src/main.rs).\n\n1. um\n2. dois\n   - dentro\n\n```rust\nfn a() {}\n```\n\n> citação\n\n---\n\n| a | b |\n|---|---|\n| 1 | 2 |", Cores())
        assertEquals(
            listOf(Parte.Titulo::class, Parte.Paragrafo::class, Parte.Lista::class, Parte.Codigo::class, Parte.Citacao::class, Parte.Fio::class, Parte.Tabela::class),
            partes.map { it::class },
        )
        val paragrafo = (partes[1] as Parte.Paragrafo).texto
        assertEquals("Um código e um link e outro.", paragrafo.text)
        assertEquals("só o endereço da web se toca", 1, paragrafo.getLinkAnnotations(0, paragrafo.length).size)
        val lista = partes[2] as Parte.Lista
        assertEquals(listOf("1.", "2."), lista.marcas)
        assertTrue(lista.itens[1].last() is Parte.Lista)
        assertEquals("rust" to "fn a() {}", (partes[3] as Parte.Codigo).let { it.lingua to it.texto })
        assertEquals(listOf(listOf("a", "b"), listOf("1", "2")), (partes[6] as Parte.Tabela).linhas.map { l -> l.map { it.text } })
    }

    @Test fun o_codigo_ganha_cor_sem_mudar_o_texto() {
        val python = "def total(self):  # soma\n    return Decimal(\"0\") + 12"
        val pronto = realce(python, "python", Cores())
        assertEquals(python, pronto.text)
        assertEquals(listOf("def", "total", "# soma", "return", "Decimal", "\"0\"", "12"), pronto.spanStyles.map { python.substring(it.start, it.end) })
        // Em Rust, o jogo da velha é de um atributo, e não de um comentário.
        assertTrue(realce("#[test]\nfn a() {} // fim", "rust", Cores()).spanStyles.map { it.start }.let { 0 !in it && it.size == 3 })
        assertTrue(realce("texto qualquer com if", "", Cores()).spanStyles.isEmpty())
        assertEquals(2, realce("SELECT nome FROM pessoas", "sql", Cores()).spanStyles.size)
    }

    @Test fun as_versoes_se_comparam_por_numero() {
        assertTrue(maisNova("0.16.10", "0.16.9") && maisNova("1.0.0", "0.99.99"))
        assertFalse(maisNova("0.16.0", "0.16.0") || maisNova("0.15.9", "0.16.0") || maisNova("", "0.16.0"))
    }

    /** O computador diz a versão, e ela vai no endereço do que se baixa. */
    @Test fun a_versao_estranha_nao_vira_endereco() {
        val nova = { versao: String -> versaoNova(Vista(pc = Pc("pc1", "Oficina", "{}", versao))) }
        assertEquals("999.0.1", nova("999.0.1"))
        listOf("", "999", "999.0.1/../../../outro/app", "999.1.0-x", "999.1\n", " 999.1", "0.0.1", "99999.1").forEach { assertNull(it, nova(it)) }
    }

    @Test fun o_cronometro_e_o_do_computador() {
        assertEquals(listOf("00:00", "00:19", "02:13", "59:59", "1:02:05"), listOf(-3L, 19L, 133L, 3599L, 3725L).map(::cronometro))
    }

    @Test fun a_coluna_da_tabela_guarda_o_lado() {
        val tabela = partesDe("| a | b | c |\n|---|:-:|---:|\n| 1 | 2 | 3 |", Cores()).single() as Parte.Tabela
        assertEquals(listOf(TextAlign.Start, TextAlign.Center, TextAlign.End), tabela.lados)
    }
}
