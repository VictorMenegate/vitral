package com.victormenegate.vitral.tela

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleResumeEffect
import com.google.zxing.BarcodeFormat
import com.journeyapps.barcodescanner.BarcodeView
import com.journeyapps.barcodescanner.DefaultDecoderFactory
import com.victormenegate.vitral.R
import com.victormenegate.vitral.ligacao.Ligacao
import com.victormenegate.vitral.ligacao.NaoPareou
import kotlinx.coroutines.launch

/** Como todo convite começa (`ponte/src/convite.rs`). */
private const val COMECO = "vitral:"

fun NaoPareou.texto(): Int = when (this) {
    NaoPareou.CodigoErrado -> R.string.codigo_errado
    NaoPareou.CodigoVencido -> R.string.codigo_vencido
    NaoPareou.NaoAchei -> R.string.codigo_sem_pc
}

/** Conecta a um computador com o código que ele mostra. `aoVoltar`: nulo quando é a primeira tela. */
@Composable
fun Parear(ligacao: Ligacao, aoVoltar: (() -> Unit)?, aoEntrar: () -> Unit) {
    val cores = LocalCores.current
    val contexto = LocalContext.current
    val area = LocalClipboard.current
    val escopo = rememberCoroutineScope()
    var lendo by rememberSaveable { mutableStateOf(false) }
    var codigo by rememberSaveable { mutableStateOf<String?>(null) }
    var falha by rememberSaveable { mutableStateOf<Int?>(null) }
    val camera = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { deixou ->
        if (deixou) lendo = true else falha = R.string.sem_camera
    }
    LaunchedEffect(codigo) {
        val porque = ligacao.parear(codigo ?: return@LaunchedEffect)
        codigo = null
        if (porque == null) aoEntrar() else falha = porque.texto()
    }
    if (lendo) {
        Leitor(aoLer = {
            lendo = false
            codigo = it
        }) { lendo = false }
        return
    }
    Box(Modifier.fillMaxSize().systemBarsPadding()) {
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 28.dp, vertical = 72.dp),
            Arrangement.spacedBy(28.dp, Alignment.CenterVertically),
            Alignment.CenterHorizontally,
        ) {
            Icone(R.drawable.vitral_v, tamanho = 72.dp, cor = Color.Unspecified)
            Escrito(stringResource(R.string.parear_titulo), Letra.grande, alinhado = TextAlign.Center)
            Column(Modifier.widthIn(max = 420.dp), Arrangement.spacedBy(14.dp)) {
                Passo(1, stringResource(R.string.parear_passo_1))
                Passo(2, stringResource(R.string.parear_passo_2))
                Passo(3, stringResource(R.string.parear_passo_3))
            }
            Column(Modifier.widthIn(max = 420.dp).fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
                BotaoPrincipal(stringResource(if (codigo == null) R.string.ler_codigo else R.string.conectando), Modifier.fillMaxWidth(), R.drawable.ic_scan_line, ligado = codigo == null) {
                    falha = null
                    val deixou = ContextCompat.checkSelfPermission(contexto, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
                    if (deixou) lendo = true else camera.launch(Manifest.permission.CAMERA)
                }
                Botao(stringResource(R.string.colar_codigo), Modifier.fillMaxWidth(), R.drawable.ic_clipboard_paste, fundo = cores.caixa, ligado = codigo == null) {
                    escopo.launch {
                        val colado = area.getClipEntry()?.clipData?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(contexto)?.toString()?.trim().orEmpty()
                        falha = if (colado.startsWith(COMECO)) null else R.string.nada_para_colar
                        if (falha == null) codigo = colado
                    }
                }
            }
            falha?.let { Escrito(stringResource(it), Letra.menor, Modifier.widthIn(max = 420.dp), cor = cores.vermelho, alinhado = TextAlign.Center) }
        }
        if (aoVoltar != null) BotaoIcone(R.drawable.ic_arrow_left, stringResource(R.string.voltar), Modifier.padding(4.dp), aoTocar = aoVoltar)
    }
}

@Composable
private fun Passo(numero: Int, texto: String) = Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
    val cores = LocalCores.current
    Box(Modifier.size(24.dp).background(cores.elevado, Redondo), Alignment.Center) { Escrito("$numero", Letra.meta, cor = cores.tenue) }
    Escrito(texto, Letra.corpo, cor = cores.tenue)
}

/** A câmera, até achar um código do Vitral. */
@Composable
private fun Leitor(aoLer: (String) -> Unit, aoFechar: () -> Unit) {
    val contexto = LocalContext.current
    val camera = remember {
        BarcodeView(contexto).apply { decoderFactory = DefaultDecoderFactory(listOf(BarcodeFormat.QR_CODE)) }
    }
    BackHandler(onBack = aoFechar)
    LaunchedEffect(camera) { camera.decodeContinuous { lido -> lido.text?.takeIf { it.startsWith(COMECO) }?.let(aoLer) } }
    LifecycleResumeEffect(camera) {
        camera.resume()
        onPauseOrDispose { camera.pause() }
    }
    Box(Modifier.fillMaxSize().background(Color.Black)) {
        AndroidView({ camera }, Modifier.fillMaxSize())
        Box(Modifier.align(Alignment.Center).size(240.dp).border(2.dp, Color.White.copy(alpha = 0.85f), RoundedCornerShape(28.dp)))
        Box(Modifier.align(Alignment.BottomCenter).systemBarsPadding().padding(28.dp).background(Color.Black.copy(alpha = 0.6f), Redondo).padding(horizontal = 18.dp, vertical = 10.dp)) {
            Escrito(stringResource(R.string.aponte), Letra.rotulo, cor = Color.White)
        }
        BotaoIcone(R.drawable.ic_x, stringResource(R.string.fechar), Modifier.systemBarsPadding().padding(4.dp), cor = Color.White, fundo = Color.Black.copy(alpha = 0.5f), aoTocar = aoFechar)
    }
}
