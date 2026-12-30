package com.victormenegate.vitral.tela

import android.Manifest
import android.content.pm.PackageManager
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import com.victormenegate.vitral.R
import com.victormenegate.vitral.dados.Andamento
import com.victormenegate.vitral.dados.AnexoLocal
import com.victormenegate.vitral.dados.Cabeca
import com.victormenegate.vitral.dados.Copia
import com.victormenegate.vitral.dados.Guarda
import com.victormenegate.vitral.dados.Opcoes
import com.victormenegate.vitral.dados.copiarAnexo
import com.victormenegate.vitral.ligacao.Ligacao
import com.victormenegate.vitral.ligacao.Resposta
import com.victormenegate.vitral.ligacao.Vista
import java.io.File
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

private val SalvarAnexos = listSaver<List<AnexoLocal>, Any>(
    save = { lista -> lista.flatMap { listOf(it.arquivo, it.nome, it.imagem) } },
    restore = { salvo -> salvo.chunked(3).map { (arquivo, nome, imagem) -> AnexoLocal(arquivo as String, nome as String, imagem as Boolean) } },
)

/** Onde o app de fotos deixa a foto tirada (`res/xml/arquivos.xml`), só até ela ser copiada. */
private const val FOTO_DA_CAMERA = "camera/foto.jpg"

/** Os anexos escolhidos e ainda não mandados. */
@Composable
fun rememberAnexos(): MutableState<List<AnexoLocal>> = rememberSaveable(stateSaver = SalvarAnexos) { mutableStateOf(emptyList()) }

/** A caixa de uma conversa que já existe (ou que está nascendo, com `chat` nulo). */
@OptIn(FlowPreview::class)
@Composable
fun CaixaDaConversa(chat: String?, cabeca: Cabeca?, vista: Vista, guarda: Guarda, ligacao: Ligacao) {
    val contexto = LocalContext.current
    val escopo = rememberCoroutineScope()
    val campo = rememberTextFieldState(if (chat != null) guarda.rascunho(chat) else "")
    val anexos = rememberAnexos()
    var escolhendo by remember { mutableStateOf<Qual?>(null) }
    if (chat != null) {
        LaunchedEffect(chat) { snapshotFlow { campo.text.toString() }.debounce(400.milliseconds).collect { guarda.gravarRascunho(chat, it) } }
        DisposableEffect(chat) { onDispose { guarda.gravarRascunho(chat, campo.text.toString()) } }
    }
    Caixa(
        campo,
        anexos,
        guarda.anexos,
        dica = stringResource(R.string.mensagem),
        ligada = chat != null,
        roda = cabeca?.roda == true,
        // Sem notícia de lá, o relógio contaria o que ninguém sabe se ainda roda.
        desde = cabeca?.andamento?.takeIf { it.tipo == Andamento.Tipo.Roda && vista.rede.vem }?.desde,
        relogio = vista.relogio,
        aoParar = { if (chat != null) escopo.launch { ligacao.fazer(chat, "parar")?.let { avisar(contexto, it) } } },
        podeEsperar = cabeca?.roda == true && cabeca.entra,
        aoMandar = { depois ->
            if (chat != null) {
                ligacao.mandarMensagem(chat, campo.text.toString().trim(), anexos.value, depois)
                campo.clearText()
                anexos.value = emptyList()
            }
        },
    ) {
        if (cabeca != null) {
            Pilula(cabeca.modelo, desenho = marcaDe(cabeca.agente)) { escolhendo = Qual.Modelo }
            cabeca.esforco?.let { Pilula(it) { escolhendo = Qual.Esforco } }
            Pilula(cabeca.modo) { escolhendo = Qual.Modo }
        }
    }
    val qual = escolhendo
    if (qual != null && chat != null) FolhaDeEscolha(qual, chat, vista, ligacao, { acao, valor -> escopo.launch { ligacao.fazer(chat, acao, "valor" to valor)?.let { avisar(contexto, it) } } }) { escolhendo = null }
}

/**
 * Onde se escreve: o texto em cima e, embaixo, dentro da mesma moldura, o que se escolhe e o botão.
 * `desde`: quando a resposta que roda começou. `podeEsperar`: segurar o botão oferece mandar só quando
 * ela acabar. `escrevendo`: o teclado já vem aberto.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Caixa(
    campo: TextFieldState,
    anexos: MutableState<List<AnexoLocal>>,
    pasta: File,
    dica: String,
    ligada: Boolean,
    roda: Boolean,
    aoParar: () -> Unit,
    podeEsperar: Boolean,
    aoMandar: (depois: Boolean) -> Unit,
    desde: Long? = null,
    relogio: Long = 0,
    escrevendo: Boolean = false,
    pilulas: @Composable RowScope.() -> Unit,
) {
    val cores = LocalCores.current
    val tato = LocalHapticFeedback.current
    var anexando by remember { mutableStateOf(false) }
    var mandando by remember { mutableStateOf(false) }
    var copiando by remember { mutableIntStateOf(0) }
    // Junta ao que estiver lá quando a cópia acabar: enquanto isso, outro anexo pode ter saído.
    val juntar = escolherAnexos(pasta, { copiando += it }) { anexos.value += it }
    val foco = remember { FocusRequester() }
    if (escrevendo) LaunchedEffect(Unit) { foco.requestFocus() }
    val pronta = ligada && copiando == 0 && (campo.text.isNotBlank() || anexos.value.isNotEmpty())
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(22.dp)).background(cores.caixa)) {
        if (anexos.value.isNotEmpty() || copiando > 0) {
            Row(Modifier.horizontalScroll(rememberScrollState()).padding(start = 12.dp, end = 12.dp, top = 12.dp), Arrangement.spacedBy(8.dp)) {
                anexos.value.forEach { anexo ->
                    Box {
                        if (anexo.imagem) FotoDaqui(anexo.arquivo, Modifier.size(64.dp).clip(CantoDaPeca)) else ChipDoAnexo(anexo.nome, Modifier.padding(end = 26.dp))
                        Box(
                            Modifier.align(Alignment.TopEnd).size(30.dp).clip(Redondo).clickable(role = Role.Button) {
                                File(anexo.arquivo).delete()
                                anexos.value -= anexo
                            }.padding(5.dp).background(cores.fundo.copy(alpha = 0.75f), Redondo),
                            Alignment.Center,
                        ) { Icone(R.drawable.ic_x, tamanho = 12.dp, cor = cores.texto, descricao = stringResource(R.string.tirar_anexo, anexo.nome)) }
                    }
                }
                if (copiando > 0) Box(Modifier.size(64.dp).clip(CantoDaPeca).background(cores.elevado), Alignment.Center) { Rodando(18.dp) }
            }
        }
        androidx.compose.foundation.text.BasicTextField(
            campo,
            Modifier.fillMaxWidth().focusRequester(foco).padding(start = 16.dp, end = 16.dp, top = 14.dp, bottom = 6.dp),
            textStyle = Letra.corpo.copy(color = cores.texto),
            cursorBrush = SolidColor(cores.destaque),
            lineLimits = TextFieldLineLimits.MultiLine(maxHeightInLines = 7),
            keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences),
            decorator = { dentro ->
                Box {
                    if (campo.text.isEmpty()) Escrito(dica, Letra.corpo, cor = cores.apagado, linhas = 1)
                    dentro()
                }
            },
        )
        Row(Modifier.padding(start = 4.dp, end = 4.dp, bottom = 2.dp), verticalAlignment = Alignment.CenterVertically) {
            BotaoIcone(R.drawable.ic_plus, stringResource(R.string.anexar), tamanho = 20.dp) { anexando = true }
            Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()), verticalAlignment = Alignment.CenterVertically, content = pilulas)
            if (desde != null) Escrito(cronometro(agora(relogio, 1) - desde), Letra.meta.copy(fontFamily = Mono), Modifier.padding(start = 8.dp, end = 4.dp), cor = cores.apagado, linhas = 1)
            if (roda) BotaoIcone(R.drawable.ic_square, stringResource(R.string.parar), cor = cores.texto, fundo = cores.elevado, tamanho = 15.dp, aoTocar = aoParar)
            if (!roda || pronta) {
                Box(
                    Modifier.size(48.dp).padding(4.dp).clip(Redondo).combinedClickable(
                        pronta,
                        role = Role.Button,
                        onLongClickLabel = stringResource(R.string.mandar_depois).takeIf { podeEsperar },
                        onLongClick = {
                            tato.performHapticFeedback(HapticFeedbackType.LongPress)
                            mandando = true
                        }.takeIf { podeEsperar },
                    ) { aoMandar(false) },
                    Alignment.Center,
                ) {
                    Box(Modifier.size(36.dp).background(if (pronta) cores.destaque else cores.elevado, Redondo), Alignment.Center) {
                        Icone(R.drawable.ic_arrow_up, tamanho = 19.dp, cor = if (pronta) cores.sobreDestaque else cores.apagado, descricao = stringResource(R.string.enviar))
                    }
                }
            }
        }
    }
    if (anexando) {
        Folha(null, { anexando = false }) {
            juntar.forEach { (titulo, icone, abrir) ->
                LinhaDaFolha(stringResource(titulo), icone = icone, aoTocar = {
                    anexando = false
                    abrir()
                })
            }
        }
    }
    if (mandando) {
        Folha(null, { mandando = false }) {
            LinhaDaFolha(stringResource(R.string.mandar_agora), stringResource(R.string.mandar_agora_texto), R.drawable.ic_arrow_up, aoTocar = {
                mandando = false
                aoMandar(false)
            })
            LinhaDaFolha(stringResource(R.string.mandar_depois), stringResource(R.string.mandar_depois_texto), R.drawable.ic_clock, aoTocar = {
                mandando = false
                aoMandar(true)
            })
        }
    }
}

/**
 * De onde vêm os anexos: a câmera, as fotos e os arquivos. Cada um com o nome, o ícone e o que abre.
 * `copiando` recebe 1 quando uma cópia começa e -1 quando ela acaba: um arquivo da nuvem demora.
 */
@Composable
private fun escolherAnexos(pasta: File, copiando: (Int) -> Unit, aoCopiar: (List<AnexoLocal>) -> Unit): List<Triple<Int, Int, () -> Unit>> {
    val contexto = LocalContext.current
    val escopo = rememberCoroutineScope()
    val grande = stringResource(R.string.anexo_grande)
    val falhou = stringResource(R.string.anexo_falhou)
    val semCamera = stringResource(R.string.sem_camera_para_foto)
    fun copiar(uris: List<Uri>) {
        if (uris.isEmpty()) return
        escopo.launch {
            copiando(1)
            val copias = withContext(Dispatchers.IO) { uris.map { copiarAnexo(contexto, it, pasta) }.also { File(contexto.cacheDir, FOTO_DA_CAMERA).delete() } }
            copiando(-1)
            if (Copia.Grande in copias) avisar(contexto, grande) else if (Copia.Falhou in copias) avisar(contexto, falhou)
            aoCopiar(copias.filterIsInstance<Copia.Pronta>().map { it.anexo })
        }
    }
    var tirada by rememberSaveable { mutableStateOf<String?>(null) }
    val tirar = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { tirou -> if (tirou) tirada?.let { copiar(listOf(Uri.parse(it))) } }
    fun abrirCamera() {
        val arquivo = File(contexto.cacheDir, FOTO_DA_CAMERA).apply { parentFile?.mkdirs() }
        val uri = FileProvider.getUriForFile(contexto, contexto.packageName + ".arquivos", arquivo)
        tirada = uri.toString()
        try {
            tirar.launch(uri)
        } catch (_: android.content.ActivityNotFoundException) {
            avisar(contexto, semCamera)
        }
    }
    // Quem declara a câmera (para o QR code) precisa dela também para chamar o app de fotos.
    val pedir = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { deixou -> if (deixou) abrirCamera() else avisar(contexto, semCamera) }
    val fotos = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(10), ::copiar)
    val arquivos = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments(), ::copiar)
    return listOf(
        Triple(R.string.camera, R.drawable.ic_camera) { if (ContextCompat.checkSelfPermission(contexto, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) abrirCamera() else pedir.launch(Manifest.permission.CAMERA) },
        Triple(R.string.fotos, R.drawable.ic_image) { fotos.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
        Triple(R.string.arquivos, R.drawable.ic_paperclip) { arquivos.launch(arrayOf("*/*")) },
    )
}

// ---------- o modelo, o esforço e o modo ----------

enum class Qual(val acao: String, val titulo: Int) {
    Modelo("modelo", R.string.modelo), Esforco("esforco", R.string.esforco), Modo("modo", R.string.modo)
}

/** O que dá para escolher, que o computador diz na hora. */
@Composable
private fun FolhaDeEscolha(qual: Qual, chat: String, vista: Vista, ligacao: Ligacao, escolher: (String, String) -> Unit, aoFechar: () -> Unit) {
    var opcoes by remember { mutableStateOf<Opcoes?>(null) }
    var falha by remember { mutableStateOf<String?>(null) }
    val sem = stringResource(R.string.sem_conexao)
    LaunchedEffect(chat, vista.rede) {
        when (val veio = ligacao.pedir(JSONObject().put("q", "opcoes").put("chat", chat))) {
            is Resposta.Veio -> opcoes = Opcoes.de(veio.json)
            is Resposta.Recusou -> falha = veio.motivo
            Resposta.SemConexao -> falha = sem
        }
    }
    Folha(stringResource(qual.titulo), aoFechar) {
        val prontas = opcoes
        if (prontas == null) {
            Box(Modifier.fillMaxWidth().padding(28.dp), Alignment.Center) { falha?.let { Escrito(it, Letra.menor, cor = LocalCores.current.tenue) } ?: Rodando(20.dp) }
            return@Folha
        }
        fun ir(valor: String) {
            escolher(qual.acao, valor)
            aoFechar()
        }
        when (qual) {
            Qual.Modelo -> Modelos(prontas.agentes, ::ir)
            Qual.Esforco -> prontas.esforcos.forEach { LinhaDaFolha(it.nome, it.descricao, marcada = it.marcada, aoTocar = { ir(it.valor) }) }
            Qual.Modo -> prontas.modos.forEach { LinhaDaFolha(it.nome, it.descricao, marcada = it.marcada, aoTocar = { ir(it.valor) }) }
        }
    }
}
