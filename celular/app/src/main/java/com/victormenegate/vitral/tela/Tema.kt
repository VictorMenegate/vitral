package com.victormenegate.vitral.tela

import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.PlatformTextStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.unit.sp
import com.victormenegate.vitral.R

/** As cores da janela do computador: ele manda as dele, e as de fábrica são as do Vitral novo. */
@Immutable
data class Cores(
    val fundo: Color = Color(0xFF05050A),
    val cartao: Color = Color(0xFF0E1020),
    val elevado: Color = Color(0xFF1E1F2E),
    val caixa: Color = Color(0xFF181A29),
    val selecao: Color = Color(0xFF0D2056),
    val borda: Color = Color(0x1FFFFFFF),
    val texto: Color = Color(0xFFF0F0F1),
    val tenue: Color = Color(0xFFADAEB3),
    val apagado: Color = Color(0xFF95969D),
    val destaque: Color = Color(0xFF3170FF),
    val sobreDestaque: Color = Color.White,
    val balao: Color = Color(0xFFE8EBF5),
    val verde: Color = Color(0xFF4ADE80),
    val ambar: Color = Color(0xFFF5B642),
    val espera: Color = Color(0xFF8ECBFF),
    val vermelho: Color = Color(0xFFF87171),
) {
    companion object {
        fun de(mapa: Map<String, String>): Cores {
            val fabrica = Cores()
            fun cor(nome: String, padrao: Color) = try {
                mapa[nome]?.let { Color(android.graphics.Color.parseColor(it)) } ?: padrao
            } catch (_: IllegalArgumentException) {
                padrao
            }
            return Cores(
                // A janela do computador deixa ver o papel de parede; aqui o fundo é cheio.
                fundo = cor("fundo", fabrica.fundo).copy(alpha = 1f),
                cartao = cor("cartao", fabrica.cartao).copy(alpha = 1f),
                elevado = cor("elevado", fabrica.elevado).copy(alpha = 1f),
                caixa = cor("caixa", fabrica.caixa).copy(alpha = 1f),
                selecao = cor("selecao", fabrica.selecao),
                borda = cor("borda", fabrica.borda),
                texto = cor("texto", fabrica.texto),
                tenue = cor("tenue", fabrica.tenue),
                apagado = cor("apagado", fabrica.apagado),
                destaque = cor("destaque", fabrica.destaque),
                sobreDestaque = cor("sobre_destaque", fabrica.sobreDestaque),
                balao = cor("balao", fabrica.balao),
                verde = cor("verde", fabrica.verde),
                ambar = cor("ambar", fabrica.ambar),
                espera = cor("espera", fabrica.espera),
                vermelho = cor("vermelho", fabrica.vermelho),
            )
        }
    }
}

val LocalCores = staticCompositionLocalOf { Cores() }

private val Inter = FontFamily(
    Font(R.font.inter_regular),
    Font(R.font.inter_medium, FontWeight.Medium),
    Font(R.font.inter_semibold, FontWeight.SemiBold),
    Font(R.font.inter_italic, style = FontStyle.Italic),
)
val Mono = FontFamily(Font(R.font.jetbrains_mono))

/** Os tamanhos de letra. Em sp: a letra maior que a pessoa escolhe no celular vale aqui. */
object Letra {
    private fun estilo(tamanho: Float, altura: Float, peso: FontWeight = FontWeight.Normal, fonte: FontFamily = Inter) = TextStyle(
        fontFamily = fonte,
        fontSize = tamanho.sp,
        lineHeight = altura.sp,
        fontWeight = peso,
        platformStyle = PlatformTextStyle(includeFontPadding = false),
        lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None),
    )

    val grande = estilo(22f, 28f, FontWeight.SemiBold)
    val titulo = estilo(16f, 21f, FontWeight.SemiBold)
    val corpo = estilo(15.5f, 23f)
    val linha = estilo(15f, 20f, FontWeight.Medium)
    val rotulo = estilo(14f, 19f, FontWeight.Medium)
    val menor = estilo(13.5f, 19f)
    val meta = estilo(12.5f, 16f)
    val secao = estilo(12.5f, 16f, FontWeight.SemiBold)
    val codigo = estilo(12.5f, 18.5f, fonte = Mono)
}
