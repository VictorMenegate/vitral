package com.victormenegate.vitral.aviso

import android.content.Context
import android.content.pm.ServiceInfo
import android.os.Build
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.Data
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.ForegroundInfo
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.OutOfQuotaPolicy
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import com.victormenegate.vitral.R
import com.victormenegate.vitral.ligacao.Ligacao
import com.victormenegate.vitral.ligacao.Rede
import com.victormenegate.vitral.vitral
import java.util.concurrent.TimeUnit
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull

private val COM_REDE = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()

/** De vez em quando, com o app fechado: conecta, vê a lista e avisa o que há de novo. */
class Olhada(contexto: Context, opcoes: WorkerParameters) : CoroutineWorker(contexto, opcoes) {
    override suspend fun doWork(): Result {
        applicationContext.vitral().ligacao.olhar()
        return Result.success()
    }

    companion object {
        private const val NOME = "olhada"

        fun marcar(contexto: Context, ligada: Boolean) {
            val trabalhos = WorkManager.getInstance(contexto)
            if (ligada) {
                val olhada = PeriodicWorkRequestBuilder<Olhada>(15, TimeUnit.MINUTES).setConstraints(COM_REDE).setInitialDelay(15, TimeUnit.MINUTES).build()
                trabalhos.enqueueUniquePeriodicWork(NOME, ExistingPeriodicWorkPolicy.KEEP, olhada)
            } else {
                trabalhos.cancelUniqueWork(NOME)
            }
        }
    }
}

/** Leva ao computador o que foi respondido na notificação: conecta, manda e solta. */
class Entrega(contexto: Context, opcoes: WorkerParameters) : CoroutineWorker(contexto, opcoes) {
    override suspend fun doWork(): Result {
        val app = applicationContext.vitral()
        val chat = inputData.getString(CHAT) ?: return Result.failure()
        app.ligacao.querer(Ligacao.RESPOSTA)
        try {
            val porque = entregar(app.ligacao, chat)
            if (porque != null) app.avisos.naoDeu(chat, porque)
        } finally {
            app.ligacao.largar(Ligacao.RESPOSTA)
        }
        return Result.success()
    }

    private suspend fun entregar(ligacao: Ligacao, chat: String): String? {
        val mensagem = inputData.getString(MENSAGEM)
        // A mensagem fica guardada até ir: sem conexão agora, ela vai quando o app abrir.
        if (mensagem != null) return ligacao.esperarASaida(mensagem)
        withTimeoutOrNull(30.seconds) { ligacao.vista.first { it.rede == Rede.Ligada } } ?: return applicationContext.getString(R.string.sem_conexao)
        val permitir = inputData.getBoolean(PERMITIR, false)
        return ligacao.fazer(chat, if (permitir) "permitir" else "negar", "pedido" to inputData.getString(PEDIDO))
    }

    /** Só o Android 11 e os mais velhos pedem isto: lá, o trabalho com pressa vira um serviço. */
    override suspend fun getForegroundInfo(): ForegroundInfo {
        val app = applicationContext.vitral()
        val aviso = app.avisos.andando(app.ligacao.vista.value)
        return if (Build.VERSION.SDK_INT >= 34) ForegroundInfo(3, aviso, ServiceInfo.FOREGROUND_SERVICE_TYPE_REMOTE_MESSAGING) else ForegroundInfo(3, aviso)
    }

    companion object {
        private const val CHAT = "chat"
        private const val PEDIDO = "pedido"
        private const val PERMITIR = "permitir"
        private const val MENSAGEM = "mensagem"

        fun permissao(contexto: Context, chat: String, pedido: String?, permitir: Boolean) =
            marcar(contexto, chat, workDataOf(CHAT to chat, PEDIDO to pedido, PERMITIR to permitir))

        fun mensagem(contexto: Context, chat: String, numero: String) = marcar(contexto, chat, workDataOf(CHAT to chat, MENSAGEM to numero))

        private fun marcar(contexto: Context, chat: String, dados: Data) {
            val entrega = OneTimeWorkRequestBuilder<Entrega>().setInputData(dados).setConstraints(COM_REDE)
                .setExpedited(OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST)
                .setBackoffCriteria(BackoffPolicy.LINEAR, 10, TimeUnit.SECONDS).build()
            WorkManager.getInstance(contexto).enqueueUniqueWork("entrega-$chat", ExistingWorkPolicy.APPEND_OR_REPLACE, entrega)
        }
    }
}
