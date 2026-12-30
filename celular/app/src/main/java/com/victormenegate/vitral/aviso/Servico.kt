package com.victormenegate.vitral.aviso

import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import com.victormenegate.vitral.ligacao.Ligacao
import com.victormenegate.vitral.ligacao.Rede
import com.victormenegate.vitral.ligacao.Vista
import com.victormenegate.vitral.vitral
import kotlin.time.Duration
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

/**
 * Segura a conexão com o app fora da tela enquanto alguma conversa trabalha, para o aviso de que ela
 * acabou (ou de que pede algo) chegar na hora. Sem nada rodando, ele se encerra: a que só espera a
 * pessoa não anda sozinha, e a resposta dada no aviso o acorda de novo (`Acoes`).
 */
class Servico : Service() {
    private val escopo = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var acordado: PowerManager.WakeLock? = null
    private var fim: Job? = null

    /** O último pedido para começar: parar por ele não derruba um que ainda está chegando. */
    private var inicio = 0

    override fun onBind(intencao: Intent?): IBinder? = null

    override fun onStartCommand(intencao: Intent?, opcoes: Int, inicio: Int): Int {
        this.inicio = inicio
        val app = vitral()
        val tipo = if (Build.VERSION.SDK_INT >= 34) ServiceInfo.FOREGROUND_SERVICE_TYPE_REMOTE_MESSAGING else 0
        ServiceCompat.startForeground(this, Avisos.NUMERO_DO_SERVICO, app.avisos.andando(app.ligacao.vista.value), tipo)
        // O app voltou à tela antes de o serviço nascer: quem segura a conexão já é ela.
        if (app.avisos.naFrente) {
            acabar()
            return START_NOT_STICKY
        }
        vivo = this
        fim?.cancel()
        fim = escopo.launch {
            app.ligacao.vista.map(::prazo).distinctUntilChanged().collectLatest { prazo ->
                if (prazo == null) return@collectLatest
                delay(prazo)
                acabar()
            }
        }
        if (acordado != null) return START_NOT_STICKY
        // Com o processador dormindo, a conexão cai de muda e o aviso não chega.
        acordado = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "vitral:resposta").apply { acquire(LIMITE.inWholeMilliseconds) }
        app.ligacao.querer(Ligacao.AVISO)
        escopo.launch {
            // Depois de `acabar`, o aviso já saiu: posto de novo, ele ficaria lá sem dono.
            app.ligacao.vista.map { it.rodando to it.rede }.distinctUntilChanged().collect {
                if (vivo == this@Servico) app.avisos.andandoMudou(app.ligacao.vista.value)
            }
        }
        escopo.launch {
            delay(LIMITE)
            acabar()
        }
        return START_NOT_STICKY
    }

    /** Em quanto tempo ele se encerra, com as coisas como estão. Nulo: segue. */
    private fun prazo(vista: Vista): Duration? = when {
        // A próxima da fila, ou a resposta que ainda vai chegar lá, pode pôr algo a rodar.
        vista.rodando == 0 -> 30.seconds
        // O computador dormiu ou caiu: insistir daqui só gasta bateria, e a olhada segue tentando.
        vista.rede != Rede.Ligada -> 5.minutes
        else -> null
    }

    private fun acabar() {
        vivo = null
        stopSelf(inicio)
    }

    override fun onDestroy() {
        if (vivo == this) vivo = null
        escopo.cancel()
        vitral().ligacao.largar(Ligacao.AVISO)
        acordado?.takeIf { it.isHeld }?.release()
        super.onDestroy()
    }

    companion object {
        /** Passou disto, quem avisa é a olhada de vez em quando. */
        private val LIMITE = 4.hours

        /** O serviço que já se mostrou ao Android. Parar um que ainda não o fez derruba o app. */
        @Volatile
        private var vivo: Servico? = null

        fun comecar(contexto: Context) {
            if (vivo != null) return
            try {
                ContextCompat.startForegroundService(contexto, Intent(contexto, Servico::class.java))
            } catch (_: IllegalStateException) {
                // O Android não deixou (o app já tinha saído da tela): fica a olhada de vez em quando.
            }
        }

        fun parar() {
            vivo?.acabar()
        }
    }
}
