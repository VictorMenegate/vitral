package com.victormenegate.vitral

import android.Manifest
import android.app.Application
import android.app.KeyguardManager
import android.app.Notification
import android.app.NotificationManager
import androidx.test.core.app.ApplicationProvider
import com.victormenegate.vitral.PcDeMentira.Companion.linha
import com.victormenegate.vitral.aviso.Acoes
import com.victormenegate.vitral.aviso.Avisos
import com.victormenegate.vitral.dados.Guarda
import com.victormenegate.vitral.dados.Linha
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** O que cada notificação diz, e o que ela deixa responder sem abrir o app. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class AvisosTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()
    private val avisos = Avisos(app, Guarda(app, PcDeMentira()::novaChave))
    private val barra = shadowOf(app.getSystemService(NotificationManager::class.java))

    @Before fun deixar_avisar() = shadowOf(app).grantPermissions(Manifest.permission.POST_NOTIFICATIONS)

    private fun avisar(vararg mais: Pair<String, Any?>): Notification {
        avisos.lista(listOf(Linha.de(linha("a", "Cupom no carrinho", mais = mais))))
        return barra.allNotifications.single()
    }

    private fun pedido(tipo: String, titulo: String, vararg mais: Pair<String, Any?>) = arrayOf(
        "tom" to "pedido", "estado" to "Permissão",
        "pedido" to JSONObject().put("id", "p1").put("tipo", tipo).put("titulo", titulo).put("negar", "Negar").put("permitir", "Permitir").also { j -> mais.forEach { (n, v) -> j.put(n, v) } },
    )

    private val Notification.linha get() = extras.getCharSequence(Notification.EXTRA_TEXT).toString()
    private val Notification.botoes get() = actions.orEmpty().map { it.title.toString() }

    @Test fun o_comando_que_cabe_se_responde_pela_notificacao() {
        val aviso = avisar(*pedido("permissao", "Rodar um comando", "comando" to "make site\nmake conferir", "no_aviso" to true))
        assertEquals("make site", aviso.linha)
        assertEquals("Rodar um comando\nmake site\nmake conferir", aviso.extras.getCharSequence(Notification.EXTRA_BIG_TEXT).toString())
        assertEquals(listOf("Negar", "Permitir"), aviso.botoes)
        assertEquals("com o celular bloqueado, permitir pede para desbloquear", listOf(false, true), aviso.actions.map { it.isAuthenticationRequired })
    }

    /** Antes do Android 12 quem confere o bloqueio é o app. */
    @Test fun bloqueado_nao_se_permite() {
        val trava = app.getSystemService(KeyguardManager::class.java)
        assertFalse(Acoes.bloqueado(app))
        shadowOf(trava).setIsDeviceLocked(true)
        assertTrue(Acoes.bloqueado(app))
        avisos.abrir("a").send()
        assertEquals("a", shadowOf(app).nextStartedActivity.getStringExtra(MainActivity.CONVERSA))
    }

    /** O que não aparece inteiro, ou pode estragar algo, só se nega daqui: permitir é com ele aberto. */
    @Test fun o_que_nao_cabe_so_se_nega() {
        assertEquals(listOf("Negar"), avisar(*pedido("permissao", "Rodar um comando", "comando" to "rm -rf dist", "perigoso" to true)).botoes)
    }

    @Test fun a_pergunta_e_a_resposta_que_acabou() {
        val pergunta = avisar(*pedido("pergunta", "Pergunta", "motivo" to "Vale para produto em promoção?"))
        assertEquals("Vale para produto em promoção?", pergunta.linha)
        assertTrue(pergunta.botoes.isEmpty())
        val pronta = avisar("tom" to "nova", "fim" to "O cupom já funciona.")
        assertEquals("O cupom já funciona.", pronta.linha)
        assertEquals(1, pronta.botoes.size)
    }
}
