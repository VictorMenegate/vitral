package com.victormenegate.vitral.tela

import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.app.NotificationManagerCompat
import androidx.lifecycle.compose.LifecycleResumeEffect
import com.victormenegate.vitral.BuildConfig
import com.victormenegate.vitral.R
import com.victormenegate.vitral.dados.Avisar
import com.victormenegate.vitral.dados.Pc
import com.victormenegate.vitral.ligacao.Ligacao
import com.victormenegate.vitral.ligacao.Rede
import com.victormenegate.vitral.ligacao.Vista
import kotlin.math.abs
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.delay

private const val PAGINA = "https://github.com/VictorMenegate/vitral"

@Composable
fun Ajustes(vista: Vista, ligacao: Ligacao, aoVoltar: () -> Unit, aoAdicionar: () -> Unit) {
    val cores = LocalCores.current
    val contexto = LocalContext.current
    val navegador = LocalUriHandler.current
    var tirando by remember { mutableStateOf<Pc?>(null) }
    var caminho by remember { mutableIntStateOf(0) }
    LaunchedEffect(vista.rede, vista.pc?.id) {
        caminho = 0
        while (vista.rede == Rede.Ligada) {
            caminho = ligacao.caminho()
            delay(3.seconds)
        }
    }
    // A pessoa pode ter ido ao Android ligar os avisos e voltado.
    var avisosLigados by remember { mutableStateOf(true) }
    LifecycleResumeEffect(Unit) {
        avisosLigados = NotificationManagerCompat.from(contexto).areNotificationsEnabled()
        onPauseOrDispose {}
    }
    Column(Modifier.fillMaxSize()) {
        Topo {
            BotaoIcone(R.drawable.ic_arrow_left, stringResource(R.string.voltar), aoTocar = aoVoltar)
            Escrito(stringResource(R.string.ajustes), Letra.titulo, Modifier.weight(1f).padding(horizontal = 4.dp), linhas = 1)
        }
        Column(Modifier.verticalScroll(rememberScrollState()).navigationBarsPadding().padding(bottom = 24.dp)) {
            RotuloDaFolha(stringResource(R.string.computadores))
            vista.pcs.forEach { pc ->
                val daVez = pc.id == vista.pc?.id
                val estado = when {
                    !daVez -> null
                    caminho > 0 -> stringResource(R.string.caminho_direto, caminho)
                    caminho < 0 -> stringResource(R.string.caminho_relay, abs(caminho))
                    else -> vista.rede.titulo()
                }
                LinhaDaFolha(pc.nome.ifEmpty { stringResource(R.string.computador) }, estado, R.drawable.ic_monitor, marcada = daVez && vista.pcs.size > 1, aoTocar = { if (!daVez) ligacao.trocarDePc(pc.id) }) {
                    BotaoIcone(R.drawable.ic_trash, stringResource(R.string.esquecer), tamanho = 18.dp) { tirando = pc }
                }
            }
            LinhaDaFolha(stringResource(R.string.adicionar_computador), icone = R.drawable.ic_plus, aoTocar = aoAdicionar)

            RotuloDaFolha(stringResource(R.string.avisos))
            listOf(
                Triple(Avisar.NaHora, R.string.avisar_na_hora, R.string.avisar_na_hora_texto),
                Triple(Avisar.DeVezEmQuando, R.string.avisar_as_vezes, R.string.avisar_as_vezes_texto),
                Triple(Avisar.Nunca, R.string.avisar_nunca, null),
            ).forEach { (qual, nome, texto) -> LinhaDaFolha(stringResource(nome), texto?.let { stringResource(it) }, marcada = vista.avisar == qual, aoTocar = { ligacao.avisar(qual) }) }
            if (!avisosLigados && vista.avisar != Avisar.Nunca) {
                LinhaDaFolha(stringResource(R.string.avisos_bloqueados), stringResource(R.string.avisos_bloqueados_texto), R.drawable.ic_bell, cor = cores.ambar, aoTocar = {
                    contexto.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", contexto.packageName, null)))
                })
            }

            RotuloDaFolha(stringResource(R.string.app_name))
            val nova = versaoNova(vista)
            if (nova != null) {
                LinhaDaFolha(stringResource(R.string.versao_nova, nova), stringResource(R.string.baixar), R.drawable.ic_download, aoTocar = { navegador.openUri(enderecoDoApp(nova)) })
            }
            LinhaDaFolha(stringResource(R.string.versao, BuildConfig.VERSION_NAME), icone = R.drawable.ic_external_link, aoTocar = { navegador.openUri(PAGINA) })
            Escrito(stringResource(R.string.privacidade), Letra.meta, Modifier.padding(horizontal = 20.dp, vertical = 16.dp), cor = cores.apagado)
        }
    }
    tirando?.let { pc ->
        Dialogo(
            stringResource(R.string.esquecer_titulo, pc.nome.ifEmpty { stringResource(R.string.computador) }),
            stringResource(R.string.esquecer_texto),
            stringResource(R.string.esquecer),
            {
                tirando = null
                ligacao.esquecerPc(pc.id)
            },
            { tirando = null },
            perigoso = true,
        )
    }
}
