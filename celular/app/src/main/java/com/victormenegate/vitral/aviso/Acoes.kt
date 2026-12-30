package com.victormenegate.vitral.aviso

import android.app.KeyguardManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import androidx.core.app.RemoteInput
import com.victormenegate.vitral.dados.Avisar
import com.victormenegate.vitral.vitral

/** Os botões da notificação. */
class Acoes : BroadcastReceiver() {
    override fun onReceive(contexto: Context, intencao: Intent) {
        val app = contexto.vitral()
        val chat = intencao.getStringExtra(CHAT) ?: return
        // Antes do Android 12 o sistema não pede o desbloqueio (`Avisos.avisar`): o aviso fica, e a
        // conversa abre com o pedido para depois dele.
        if (intencao.action == PERMITIR && bloqueado(contexto)) return app.avisos.abrir(chat).send()
        app.avisos.tirar(chat)
        // O que ela responde põe a conversa a rodar, e o aviso do fim também tem de chegar na hora.
        if (app.guarda.avisar == Avisar.NaHora) Servico.comecar(app)
        when (intencao.action) {
            PERMITIR, NEGAR -> Entrega.permissao(app, chat, intencao.getStringExtra(PEDIDO), intencao.action == PERMITIR)
            RESPONDER -> {
                val texto = RemoteInput.getResultsFromIntent(intencao)?.getCharSequence(TEXTO)?.toString()?.trim().orEmpty()
                if (texto.isNotEmpty()) Entrega.mensagem(app, chat, app.ligacao.mandarMensagem(chat, texto, emptyList()))
            }
        }
    }

    companion object {
        const val PERMITIR = "permitir"
        const val NEGAR = "negar"
        const val RESPONDER = "responder"
        const val CHAT = "chat"
        const val PEDIDO = "pedido"
        const val TEXTO = "texto"

        fun bloqueado(contexto: Context) = contexto.getSystemService(KeyguardManager::class.java)?.isDeviceLocked == true
    }
}
