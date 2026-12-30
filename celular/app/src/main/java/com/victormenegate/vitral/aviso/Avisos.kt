package com.victormenegate.vitral.aviso

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.RemoteInput
import androidx.core.content.ContextCompat
import com.victormenegate.vitral.MainActivity
import com.victormenegate.vitral.R
import com.victormenegate.vitral.dados.Avisar
import com.victormenegate.vitral.dados.Guarda
import com.victormenegate.vitral.dados.Linha
import com.victormenegate.vitral.dados.Pedido
import com.victormenegate.vitral.dados.Tom
import com.victormenegate.vitral.ligacao.Rede
import com.victormenegate.vitral.ligacao.Vista

/** As notificações: a conversa que acabou, a que pede permissão e a que falhou. */
class Avisos(private val app: Context, private val guarda: Guarda) {
    private val gerente = NotificationManagerCompat.from(app)

    /** O app está na tela: a lista e a conversa já mostram, e a notificação seria repetida. */
    @Volatile
    var naFrente = false

    init {
        val conversas = NotificationChannel(CONVERSAS, app.getString(R.string.canal_conversas), NotificationManager.IMPORTANCE_HIGH)
        val andando = NotificationChannel(ANDANDO, app.getString(R.string.canal_andando), NotificationManager.IMPORTANCE_LOW).apply { setShowBadge(false) }
        app.getSystemService(NotificationManager::class.java).createNotificationChannels(listOf(conversas, andando))
    }

    /** A lista mudou: avisa o que é novo e tira o que já foi visto ou respondido. */
    fun lista(linhas: List<Linha>) {
        val novidades = Novidades(linhas, guarda.avisados)
        novidades.resolvidas.forEach { gerente.cancel(it, NUMERO) }
        if (!naFrente && guarda.avisar != Avisar.Nunca) novidades.novas.forEach(::avisar)
        guarda.avisados = novidades.marcas
    }

    fun tirar(chat: String) = gerente.cancel(chat, NUMERO)

    fun tirarTudo() = gerente.cancelAll()

    private fun podeAvisar() =
        Build.VERSION.SDK_INT < 33 || ContextCompat.checkSelfPermission(app, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

    private fun avisar(linha: Linha) {
        if (!podeAvisar()) return
        val pedido = linha.pedido.takeIf { linha.tom == Tom.Pedido }
        val texto = when (linha.tom) {
            Tom.Nova -> linha.fim ?: app.getString(R.string.aviso_terminou)
            else -> listOfNotNull(pedido?.titulo ?: linha.estado, pedido?.let { it.comando ?: it.motivo } ?: linha.faz).filter { it.isNotBlank() }.joinToString("\n")
        }
        val aviso = NotificationCompat.Builder(app, CONVERSAS)
            .setSmallIcon(R.drawable.vitral_aviso)
            .setColor(AZUL)
            .setContentTitle(linha.titulo)
            .setContentText(pedido?.emUmaLinha ?: texto.lineSequence().first())
            .setStyle(NotificationCompat.BigTextStyle().bigText(texto))
            .setSubText(linha.estado ?: app.getString(R.string.aviso_terminou))
            .setContentIntent(abrir(linha.id))
            .setAutoCancel(true)
            .setCategory(NotificationCompat.CATEGORY_MESSAGE)
        // Permitir e responder fazem o agente agir no computador: com o celular bloqueado, só depois
        // de desbloquear (do Android 12 em diante).
        if (pedido?.tipo == Pedido.Tipo.Permissao) {
            aviso.addAction(0, pedido.negar, acao(linha.id, Acoes.NEGAR, pedido.id))
            // O que pode estragar algo, ou não cabe aqui, só se permite com o pedido inteiro aberto.
            if (pedido.noAviso) aviso.addAction(NotificationCompat.Action.Builder(0, pedido.permitir, acao(linha.id, Acoes.PERMITIR, pedido.id)).setAuthenticationRequired(true).build())
        } else if (linha.tom == Tom.Nova) {
            aviso.addAction(responder(linha.id))
        }
        publicar(linha.id, NUMERO, aviso.build())
    }

    private fun publicar(chat: String?, numero: Int, aviso: Notification) {
        if (!podeAvisar()) return
        try {
            gerente.notify(chat, numero, aviso)
        } catch (_: SecurityException) {
            // A permissão saiu entre a pergunta e agora.
        }
    }

    /** A resposta pela notificação não foi: diz, e o toque abre a conversa. */
    fun naoDeu(chat: String, porque: String) {
        val titulo = guarda.atual?.let { pc -> guarda.lista(pc.id)?.optJSONArray("chats") }?.let { chats ->
            (0 until chats.length()).map(chats::getJSONObject).find { it.optString("id") == chat }?.optString("titulo")
        }
        val aviso = NotificationCompat.Builder(app, CONVERSAS)
            .setSmallIcon(R.drawable.vitral_aviso)
            .setColor(AZUL)
            .setContentTitle(titulo ?: app.getString(R.string.app_name))
            .setContentText(porque)
            .setContentIntent(abrir(chat))
            .setAutoCancel(true)
        publicar(chat, NUMERO, aviso.build())
    }

    /** O aviso fixo de quem segura a conexão com o app fora da tela (`Servico`, `Entrega`). */
    fun andando(vista: Vista): Notification {
        val titulo = when {
            vista.rodando > 0 -> app.resources.getQuantityString(R.plurals.conversas_rodando, vista.rodando, vista.rodando)
            vista.rede == Rede.Ligada -> app.getString(R.string.rede_ligada)
            else -> app.getString(R.string.conectando)
        }
        return NotificationCompat.Builder(app, ANDANDO)
            .setSmallIcon(R.drawable.vitral_aviso)
            .setColor(AZUL)
            .setContentTitle(titulo)
            .setContentText(if (vista.rodando > 0) app.getString(R.string.aviso_quando_acabar) else null)
            .setContentIntent(abrir(null))
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_DEFERRED)
            .build()
    }

    fun andandoMudou(vista: Vista) = publicar(null, NUMERO_DO_SERVICO, andando(vista))

    fun abrir(chat: String?): PendingIntent {
        val intencao = Intent(app, MainActivity::class.java).setFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        // O endereço é só para uma intenção não valer pela da outra conversa: o app abre pelo extra.
        if (chat != null) intencao.setData(Uri.fromParts("vitral-conversa", chat, null)).putExtra(MainActivity.CONVERSA, chat)
        return PendingIntent.getActivity(app, 0, intencao, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
    }

    private fun acao(chat: String, qual: String, pedido: String?): PendingIntent {
        val intencao = Intent(app, Acoes::class.java).setAction(qual).setData(Uri.fromParts("vitral-conversa", chat, qual))
            .putExtra(Acoes.CHAT, chat).putExtra(Acoes.PEDIDO, pedido)
        // O sistema põe o texto escrito dentro da intenção de responder: essa não pode ser imutável.
        val troca = if (qual == Acoes.RESPONDER && Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else if (qual == Acoes.RESPONDER) 0 else PendingIntent.FLAG_IMMUTABLE
        return PendingIntent.getBroadcast(app, 0, intencao, PendingIntent.FLAG_UPDATE_CURRENT or troca)
    }

    private fun responder(chat: String): NotificationCompat.Action {
        val campo = RemoteInput.Builder(Acoes.TEXTO).setLabel(app.getString(R.string.responder)).build()
        return NotificationCompat.Action.Builder(0, app.getString(R.string.responder), acao(chat, Acoes.RESPONDER, null))
            .addRemoteInput(campo).setAllowGeneratedReplies(false).setAuthenticationRequired(true).build()
    }

    companion object {
        const val CONVERSAS = "conversas"
        const val ANDANDO = "andando"
        const val NUMERO_DO_SERVICO = 1
        private const val NUMERO = 2
        private const val AZUL = 0xFF3170FF.toInt()
    }
}
