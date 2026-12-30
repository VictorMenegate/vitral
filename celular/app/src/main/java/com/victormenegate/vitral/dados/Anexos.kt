package com.victormenegate.vitral.dados

import android.content.Context
import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.Build
import android.provider.OpenableColumns
import java.io.File
import java.io.IOException
import java.util.UUID

/** O maior arquivo que o computador recebe (`ponte/src/pc.rs`, TETO_DO_ARQUIVO). */
const val MAIOR_ANEXO = 24L * 1024 * 1024

/** Os agentes olham as imagens com até uns 1.600 de lado: mandar mais só gasta a conexão. */
private const val LADO = 2048

/** Uma imagem até este tamanho vai como está. */
private const val IMAGEM_PEQUENA = 1_500_000L

sealed interface Copia {
    data class Pronta(val anexo: AnexoLocal) : Copia
    data object Grande : Copia
    data object Falhou : Copia
}

/** Copia para o app o que a pessoa escolheu: a permissão de ler o original acaba com a tela. */
fun copiarAnexo(contexto: Context, uri: Uri, pasta: File): Copia {
    val tipo = contexto.contentResolver.getType(uri).orEmpty()
    val nome = nomeDe(contexto, uri) ?: "arquivo"
    val destino = File(pasta, UUID.randomUUID().toString())
    val imagem = tipo.startsWith("image/")
    try {
        val lidos = contexto.contentResolver.openInputStream(uri)?.use { entrada ->
            destino.outputStream().use { saida -> entrada.copyTo(saida) }
        } ?: return Copia.Falhou
        // O HEIC da câmera nem todo agente abre: vira JPEG, como as fotos grandes.
        val estranha = tipo !in listOf("image/png", "image/jpeg", "image/webp", "image/gif")
        if (imagem && (lidos > IMAGEM_PEQUENA || estranha) && reduzir(destino)) {
            return Copia.Pronta(AnexoLocal(destino.path, nome, true))
        }
        if (destino.length() > MAIOR_ANEXO) {
            destino.delete()
            return Copia.Grande
        }
        return Copia.Pronta(AnexoLocal(destino.path, nome, imagem && !estranha))
    } catch (_: IOException) {
        destino.delete()
        return Copia.Falhou
    } catch (_: RuntimeException) {
        // Sem permissão, ou o app de onde ele vem falhou: o daqui não cai por isso.
        destino.delete()
        return Copia.Falhou
    }
}

private fun nomeDe(contexto: Context, uri: Uri): String? = try {
    contexto.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null }
} catch (_: RuntimeException) {
    null
} ?: uri.lastPathSegment?.substringAfterLast('/')

/** Troca a imagem por uma menor, já em pé. Falso se o Android não a abriu. */
private fun reduzir(arquivo: File): Boolean {
    if (Build.VERSION.SDK_INT < 28) return false
    val imagem = try {
        ImageDecoder.decodeBitmap(ImageDecoder.createSource(arquivo)) { leitor, dados, _ ->
            val maior = maxOf(dados.size.width, dados.size.height)
            if (maior > LADO) {
                val razao = LADO.toFloat() / maior
                leitor.setTargetSize((dados.size.width * razao).toInt().coerceAtLeast(1), (dados.size.height * razao).toInt().coerceAtLeast(1))
            }
            leitor.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
        }
    } catch (_: IOException) {
        return false
    }
    val nova = File(arquivo.path + ".menor")
    // Em JPEG, o que é transparente viraria preto.
    val formato = if (imagem.hasAlpha()) Bitmap.CompressFormat.PNG else Bitmap.CompressFormat.JPEG
    val gravou = nova.outputStream().use { imagem.compress(formato, 88, it) }
    imagem.recycle()
    return gravou && nova.renameTo(arquivo)
}
