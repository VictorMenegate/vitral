package com.victormenegate.vitral.tela

import android.Manifest
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.victormenegate.vitral.Chegada
import com.victormenegate.vitral.R
import com.victormenegate.vitral.VitralApp
import com.victormenegate.vitral.dados.Foto
import com.victormenegate.vitral.ligacao.Ligacao
import com.victormenegate.vitral.ligacao.Vista

/** As telas, em texto: a pilha delas sobrevive ao Android fechar o app por baixo. */
private const val LISTA = "lista"
private const val NOVA = "nova"
private const val AJUSTES = "ajustes"
private const val PAREAR = "parear"

/** A conversa de id tal, e a que ainda está nascendo da mensagem de número tal. */
private const val CONVERSA = "c:"
private const val NASCENDO = "n:"

/** Abre a imagem na tela inteira. */
val LocalVerFoto = staticCompositionLocalOf<(String, Foto) -> Unit> { { _, _ -> } }

@Composable
fun Tema(cores: Cores, conteudo: @Composable () -> Unit) {
    val esquema = remember(cores) {
        darkColorScheme(
            primary = cores.destaque,
            onPrimary = cores.sobreDestaque,
            background = cores.fundo,
            onBackground = cores.texto,
            surface = cores.cartao,
            onSurface = cores.texto,
            onSurfaceVariant = cores.tenue,
            surfaceContainerHigh = cores.cartao,
            surfaceTint = cores.cartao,
            outline = cores.borda,
            error = cores.vermelho,
        )
    }
    MaterialTheme(esquema) {
        CompositionLocalProvider(LocalCores provides cores, LocalContentColor provides cores.texto, LocalTextStyle provides Letra.corpo, content = conteudo)
    }
}

@Composable
fun Vitral(app: VitralApp, chegada: Chegada?, aoChegar: () -> Unit) {
    val ligacao = app.ligacao
    val vista by ligacao.vista.collectAsStateWithLifecycle()
    val cores = remember(vista.cores) { Cores.de(vista.cores) }
    Tema(cores) {
        CompositionLocalProvider(LocalImagens provides app.imagens) {
            Box(Modifier.fillMaxSize().background(cores.fundo)) {
                if (vista.carregada) Telas(app, vista, chegada, aoChegar)
            }
        }
    }
}

@Composable
private fun Telas(app: VitralApp, vista: Vista, chegada: Chegada?, aoChegar: () -> Unit) {
    val ligacao = app.ligacao
    var pilha by rememberSaveable { mutableStateOf(listOf(LISTA)) }
    var foto by remember { mutableStateOf<Pair<String, Foto>?>(null) }
    var convite by rememberSaveable { mutableStateOf<String?>(null) }
    // As que nasceram aqui seguem com a chave de antes: a tela que mostra a mensagem indo é a mesma
    // em que a resposta chega.
    val nasceu = remember(vista.nascidas) { vista.nascidas.entries.associate { (n, chat) -> CONVERSA + chat to NASCENDO + n } }
    fun chave(tela: String) = nasceu[tela] ?: tela
    fun ir(tela: String) {
        if (pilha.last() != tela) pilha = pilha + tela
    }
    fun voltar() {
        if (pilha.size > 1) pilha = pilha.dropLast(1)
    }

    LaunchedEffect(vista.nascidas) {
        pilha = pilha.map { tela -> vista.nascidas[tela.removePrefix(NASCENDO)]?.takeIf { tela.startsWith(NASCENDO) }?.let { CONVERSA + it } ?: tela }
    }
    LaunchedEffect(chegada) {
        when (chegada) {
            is Chegada.Conversa -> pilha = listOf(LISTA, CONVERSA + chegada.chat)
            is Chegada.Convite -> convite = chegada.texto
            null -> return@LaunchedEffect
        }
        foto = null
        aoChegar()
    }
    // Outro computador: as conversas da pilha não são dele.
    var de by rememberSaveable { mutableStateOf(vista.pc?.id) }
    LaunchedEffect(vista.pc?.id) {
        if (de != vista.pc?.id) {
            de = vista.pc?.id
            pilha = listOf(LISTA)
        }
    }
    val noTopo = pilha.last()
    val aberta = noTopo.takeIf { it.startsWith(CONVERSA) && vista.pc != null }?.removePrefix(CONVERSA)
    LaunchedEffect(aberta, vista.pc?.id) { if (aberta != null) ligacao.abrir(aberta) else ligacao.fechar() }
    PedirAvisos(app, vista)
    BackHandler(pilha.size > 1 && vista.pc != null) { voltar() }

    val estados = rememberSaveableStateHolder()
    val passo = with(LocalDensity.current) { 8.dp.roundToPx() }
    CompositionLocalProvider(LocalVerFoto provides { chat, qual -> foto = chat to qual }) {
        AnimatedContent(
            targetState = if (vista.pc == null) listOf(PAREAR) else pilha,
            modifier = Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)),
            transitionSpec = {
                val indo = targetState.size >= initialState.size
                (fadeIn(tween(180)) + slideInHorizontally(tween(180)) { if (indo) passo else -passo }) togetherWith fadeOut(tween(90))
            },
            contentKey = { chave(it.last()) },
            label = "telas",
        ) { telas ->
            val tela = telas.last()
            estados.SaveableStateProvider(chave(tela)) {
                when {
                    tela == NOVA -> Nova(vista, app.guarda, ligacao, ::voltar) { n -> pilha = pilha.dropLast(1) + (NASCENDO + n) }
                    tela == AJUSTES -> Ajustes(vista, ligacao, ::voltar) { ir(PAREAR) }
                    tela == PAREAR -> Parear(ligacao, aoVoltar = if (vista.pc == null) null else ::voltar) { pilha = listOf(LISTA) }
                    tela.startsWith(CONVERSA) || tela.startsWith(NASCENDO) ->
                        TelaDaConversa(tela.takeIf { it.startsWith(CONVERSA) }?.removePrefix(CONVERSA), chave(tela).takeIf { it.startsWith(NASCENDO) }?.removePrefix(NASCENDO), vista, app.guarda, ligacao, noTopo == tela, ::voltar)
                    else -> Lista(vista, ligacao, { ir(CONVERSA + it) }, { ir(NOVA) }, { ir(AJUSTES) })
                }
            }
        }
        foto?.let { (chat, qual) -> VerFoto(chat, qual) { foto = null } }
    }
    convite?.let { texto -> ConfirmarConvite(ligacao, texto, { pilha = listOf(LISTA) }) { convite = null } }
    vista.removidoDe?.let { nome ->
        Dialogo(stringResource(R.string.removido_titulo), stringResource(R.string.removido_texto, nome), stringResource(R.string.entendi), ligacao::viuRemocao, ligacao::viuRemocao, sem = null)
    }
}

/** Pede para avisar depois do primeiro computador, quando já há o que avisar. */
@Composable
private fun PedirAvisos(app: VitralApp, vista: Vista) {
    if (Build.VERSION.SDK_INT < 33) return
    val pedir = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
    LaunchedEffect(vista.comLista) {
        if (vista.comLista && !app.guarda.pediuAvisos) {
            app.guarda.pediuAvisos = true
            pedir.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }
}

/**
 * O QR code lido pela câmera do celular abre o app: antes de entrar no computador, a pessoa confirma.
 * Outro que chegue entra no lugar deste, e também espera o toque; com este já conectando, fica de fora.
 */
@Composable
fun ConfirmarConvite(ligacao: Ligacao, chegou: String, aoEntrar: () -> Unit, aoFechar: () -> Unit) {
    var convite by remember { mutableStateOf(chegou) }
    var falha by remember { mutableStateOf<Int?>(null) }
    var indo by remember { mutableStateOf(false) }
    LaunchedEffect(chegou) {
        if (!indo && convite != chegou) {
            convite = chegou
            falha = null
        }
    }
    if (indo) {
        LaunchedEffect(Unit) {
            val porque = ligacao.parear(convite)
            indo = false
            if (porque == null) {
                aoEntrar()
                aoFechar()
            } else {
                falha = porque.texto()
            }
        }
    }
    Dialogo(
        titulo = stringResource(R.string.conectar_titulo),
        texto = stringResource(falha ?: if (indo) R.string.conectando else R.string.conectar_texto),
        sim = stringResource(if (falha == null) R.string.conectar else R.string.tentar_de_novo),
        aoConfirmar = {
            falha = null
            indo = true
        },
        aoFechar = { if (!indo) aoFechar() },
        ligado = !indo,
    )
}

/** Uma pergunta de sim ou não. `sem`: o texto do botão que desiste, ou nenhum. */
@Composable
fun Dialogo(
    titulo: String,
    texto: String?,
    sim: String,
    aoConfirmar: () -> Unit,
    aoFechar: () -> Unit,
    sem: String? = stringResource(R.string.cancelar),
    perigoso: Boolean = false,
    ligado: Boolean = true,
    corpo: (@Composable () -> Unit)? = null,
) {
    val cores = LocalCores.current
    AlertDialog(
        aoFechar,
        confirmButton = {
            TextButton(aoConfirmar, enabled = ligado) { Escrito(sim, Letra.rotulo, cor = (if (perigoso) cores.vermelho else cores.espera).copy(alpha = if (ligado) 1f else 0.5f)) }
        },
        dismissButton = sem?.let { { TextButton(aoFechar) { Escrito(it, Letra.rotulo, cor = cores.tenue) } } },
        title = { Escrito(titulo, Letra.titulo) },
        text = corpo ?: texto?.let { { Escrito(it, Letra.menor, cor = cores.tenue) } },
        containerColor = cores.cartao,
    )
}
