package com.victormenegate.vitral

import android.app.KeyguardManager
import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.victormenegate.vitral.aviso.Acoes
import com.victormenegate.vitral.aviso.Olhada
import com.victormenegate.vitral.aviso.Servico
import com.victormenegate.vitral.dados.Avisar
import com.victormenegate.vitral.ligacao.Ligacao
import com.victormenegate.vitral.tela.Vitral

/** O que abriu o app: o toque numa notificação, ou a câmera do celular no QR code do computador. */
sealed interface Chegada {
    data class Conversa(val chat: String) : Chegada
    data class Convite(val texto: String) : Chegada
}

class MainActivity : ComponentActivity() {
    private var chegada by mutableStateOf<Chegada?>(null)

    override fun onCreate(salvo: Bundle?) {
        super.onCreate(salvo)
        SystemBarStyle.dark(Color.TRANSPARENT).let { enableEdgeToEdge(it, it) }
        if (salvo == null) chegar(intent)
        setContent { Vitral(vitral(), chegada) { chegada = null } }
    }

    override fun onNewIntent(intencao: Intent) {
        super.onNewIntent(intencao)
        chegar(intencao)
    }

    private fun chegar(intencao: Intent) {
        val endereco = intencao.data?.takeIf { intencao.action == Intent.ACTION_VIEW && it.scheme == "vitral" }
        chegada = intencao.getStringExtra(CONVERSA)?.let(Chegada::Conversa) ?: endereco?.let { Chegada.Convite(it.toString()) } ?: return
        // O Permitir tocado com o celular bloqueado (`Acoes`): sem pedir o desbloqueio, nada parece acontecer.
        if (Acoes.bloqueado(this)) getSystemService(KeyguardManager::class.java).requestDismissKeyguard(this, null)
    }

    override fun onStart() {
        super.onStart()
        val app = vitral()
        app.avisos.naFrente = true
        app.ligacao.querer(Ligacao.TELA)
        app.ligacao.frente(true)
        Servico.parar()
    }

    override fun onStop() {
        super.onStop()
        // Girar o celular refaz a tela, e não é sair dela.
        if (isChangingConfigurations) return
        val app = vitral()
        val vista = app.ligacao.vista.value
        app.avisos.naFrente = false
        app.ligacao.frente(false)
        // A mensagem que ainda vai indo também conta: chegando lá, a conversa roda.
        if (vista.avisar == Avisar.NaHora && (vista.rodando > 0 || vista.porMandar.any { it.erro == null })) Servico.comecar(this)
        Olhada.marcar(this, vista.pc != null && vista.avisar != Avisar.Nunca)
        app.ligacao.largar(Ligacao.TELA)
    }

    companion object {
        const val CONVERSA = "conversa"
    }
}
