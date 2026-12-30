package com.victormenegate.vitral.tela

import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.victormenegate.vitral.R
import com.victormenegate.vitral.dados.Foto
import com.victormenegate.vitral.ligacao.Ligacao
import com.victormenegate.vitral.ligacao.Resposta
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import org.json.JSONObject

/** As imagens da conversa, que ficam no computador e vêm no tamanho em que aparecem. */
class Imagens(private val ligacao: Ligacao) {
    private val memoria = object : LruCache<String, ImageBitmap>(64 * 1024) {
        override fun sizeOf(chave: String, imagem: ImageBitmap) = imagem.width * imagem.height * 4 / 1024
    }

    /** Poucas por vez: a lista rolada depressa não enche a conexão. */
    private val vez = Semaphore(3)

    private fun chave(chat: String, foto: Foto, lado: Int) = "$chat/${foto.item}/${foto.n}/$lado"

    fun pronta(chat: String, foto: Foto, lado: Int): ImageBitmap? = memoria[chave(chat, foto, lado)]

    suspend fun pegar(chat: String, foto: Foto, lado: Int): ImageBitmap? = pronta(chat, foto, lado) ?: vez.withPermit {
        val pergunta = JSONObject().put("q", "imagem").put("chat", chat).put("i", foto.item).put("n", foto.n).put("lado", lado)
        val veio = ligacao.pedir(pergunta) as? Resposta.Veio ?: return@withPermit null
        withContext(Dispatchers.Default) { abrir(lado) { opcoes -> BitmapFactory.decodeByteArray(veio.bytes, 0, veio.bytes.size, opcoes) } }
            ?.also { memoria.put(chave(chat, foto, lado), it) }
    }

    companion object {
        /** Abre no tamanho mais perto de `lado`: a foto da câmera inteira na memória derruba o app. */
        fun abrir(lado: Int, ler: (BitmapFactory.Options) -> android.graphics.Bitmap?): ImageBitmap? {
            val medida = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            ler(medida)
            var amostra = 1
            while (maxOf(medida.outWidth, medida.outHeight) / (amostra * 2) >= lado) amostra *= 2
            return ler(BitmapFactory.Options().apply { inSampleSize = amostra })?.asImageBitmap()
        }

        fun doArquivo(arquivo: String, lado: Int): ImageBitmap? = abrir(lado) { BitmapFactory.decodeFile(arquivo, it) }
    }
}

val LocalImagens = staticCompositionLocalOf<Imagens?> { null }

/** Uma imagem do computador. A que não veio diz, e o toque tenta de novo. */
@Composable
fun FotoDoPc(
    chat: String,
    foto: Foto,
    lado: Int,
    modifier: Modifier = Modifier,
    corte: ContentScale = ContentScale.Crop,
    fundo: Color = LocalCores.current.caixa,
    aoTocar: (() -> Unit)? = null,
) {
    val cores = LocalCores.current
    val imagens = LocalImagens.current
    var imagem by remember(chat, foto, lado) { mutableStateOf(imagens?.pronta(chat, foto, lado)) }
    var tentativa by remember { mutableIntStateOf(0) }
    var falhou by remember(chat, foto) { mutableStateOf(false) }
    LaunchedEffect(chat, foto, lado, tentativa) {
        if (imagem == null) {
            falhou = false
            imagem = imagens?.pegar(chat, foto, lado)
            falhou = imagem == null
        }
    }
    Box(
        modifier.background(fundo).then(
            when {
                falhou -> Modifier.clickable { tentativa++ }
                aoTocar != null -> Modifier.clickable(onClick = aoTocar)
                else -> Modifier
            },
        ),
        Alignment.Center,
    ) {
        val pronta = imagem
        when {
            pronta != null -> Image(pronta, stringResource(R.string.imagem), Modifier.fillMaxSize(), contentScale = corte)
            falhou -> Icone(R.drawable.ic_rotate_ccw, tamanho = 18.dp, cor = cores.apagado, descricao = stringResource(R.string.tentar_de_novo))
        }
    }
}

/** Uma imagem escolhida neste celular, antes de ela ir. */
@Composable
fun FotoDaqui(arquivo: String, modifier: Modifier = Modifier) {
    var imagem by remember(arquivo) { mutableStateOf<ImageBitmap?>(null) }
    LaunchedEffect(arquivo) { imagem = withContext(Dispatchers.IO) { if (File(arquivo).exists()) Imagens.doArquivo(arquivo, 480) else null } }
    Box(modifier.background(LocalCores.current.caixa)) {
        imagem?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
    }
}

/** A imagem na tela inteira: dois dedos (ou dois toques) aproximam. */
@Composable
fun VerFoto(chat: String, foto: Foto, aoFechar: () -> Unit) {
    val imagens = LocalImagens.current
    var escala by remember { mutableFloatStateOf(1f) }
    var lugar by remember { mutableStateOf(Offset.Zero) }
    BackHandler(onBack = aoFechar)
    Box(
        Modifier.fillMaxSize().background(Color.Black).pointerInput(Unit) {
            detectTapGestures(onDoubleTap = {
                lugar = Offset.Zero
                escala = if (escala > 1f) 1f else 2.5f
            })
        }.pointerInput(Unit) {
            detectTransformGestures { _, arrasto, zoom, _ ->
                escala = (escala * zoom).coerceIn(1f, 6f)
                // Não deixa a imagem sair inteira da tela.
                val folga = Offset(size.width * (escala - 1f) / 2f, size.height * (escala - 1f) / 2f)
                val novo = lugar + arrasto
                lugar = Offset(novo.x.coerceIn(-folga.x, folga.x), novo.y.coerceIn(-folga.y, folga.y))
            }
        },
    ) {
        val perto = Modifier.fillMaxSize().graphicsLayer {
            scaleX = escala
            scaleY = escala
            translationX = lugar.x
            translationY = lugar.y
        }
        // A que já estava na conversa segura o lugar até a grande chegar.
        val menor = remember(foto) { listOf(1200, 640).firstNotNullOfOrNull { imagens?.pronta(chat, foto, it) } }
        if (menor != null) Image(menor, null, perto, contentScale = ContentScale.Fit)
        FotoDoPc(chat, foto, 2400, perto, ContentScale.Fit, Color.Transparent)
        BotaoIcone(R.drawable.ic_x, stringResource(R.string.fechar), Modifier.systemBarsPadding().padding(4.dp), cor = Color.White, fundo = Color.Black.copy(alpha = 0.5f), aoTocar = aoFechar)
    }
}
