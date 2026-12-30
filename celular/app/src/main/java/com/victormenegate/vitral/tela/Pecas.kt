package com.victormenegate.vitral.tela

import androidx.annotation.DrawableRes
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.victormenegate.vitral.R

/** Os cantos de tudo o que se toca: 45% da altura, como na janela do computador. */
val Redondo = RoundedCornerShape(45)
val CantoDoCartao = RoundedCornerShape(16.dp)
val CantoDaPeca = RoundedCornerShape(12.dp)

/** Um texto no estilo dele, na cor do texto. */
@Composable
fun Escrito(
    texto: String,
    estilo: TextStyle,
    modifier: Modifier = Modifier,
    cor: Color = LocalCores.current.texto,
    linhas: Int = Int.MAX_VALUE,
    corte: TextOverflow = TextOverflow.Ellipsis,
    alinhado: TextAlign? = null,
) = Text(texto, modifier, color = cor, style = estilo, maxLines = linhas, overflow = corte, textAlign = alinhado)

@Composable
fun Icone(@DrawableRes qual: Int, modifier: Modifier = Modifier, tamanho: Dp = 20.dp, cor: Color = LocalCores.current.tenue, descricao: String? = null) =
    Icon(painterResource(qual), descricao, modifier.size(tamanho), cor)

/** Um botão só com o desenho. O alvo tem 48, mesmo que o fundo seja menor. */
@Composable
fun BotaoIcone(
    @DrawableRes qual: Int,
    descricao: String,
    modifier: Modifier = Modifier,
    cor: Color = LocalCores.current.tenue,
    fundo: Color = Color.Transparent,
    tamanho: Dp = 20.dp,
    ligado: Boolean = true,
    aoTocar: () -> Unit,
) = Box(modifier.size(48.dp).padding(4.dp).clip(Redondo).clickable(ligado, role = Role.Button, onClick = aoTocar), Alignment.Center) {
    Box(Modifier.size(36.dp).clip(Redondo).background(fundo), Alignment.Center) {
        Icone(qual, tamanho = tamanho, cor = if (ligado) cor else cor.copy(alpha = 0.35f), descricao = descricao)
    }
}

@Composable
fun Botao(
    texto: String,
    modifier: Modifier = Modifier,
    @DrawableRes icone: Int? = null,
    fundo: Color = LocalCores.current.elevado,
    cor: Color = LocalCores.current.texto,
    ligado: Boolean = true,
    aoTocar: () -> Unit,
) = Row(
    modifier.heightIn(min = 44.dp).clip(Redondo).background(if (ligado) fundo else fundo.copy(alpha = 0.5f)).clickable(ligado, role = Role.Button, onClick = aoTocar).padding(horizontal = 18.dp, vertical = 10.dp),
    Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
    Alignment.CenterVertically,
) {
    if (icone != null) Icone(icone, tamanho = 18.dp, cor = cor)
    Escrito(texto, Letra.rotulo, cor = if (ligado) cor else cor.copy(alpha = 0.6f), linhas = 1)
}

/** O botão da ação principal da tela. */
@Composable
fun BotaoPrincipal(texto: String, modifier: Modifier = Modifier, @DrawableRes icone: Int? = null, ligado: Boolean = true, aoTocar: () -> Unit) =
    Botao(texto, modifier, icone, LocalCores.current.destaque, LocalCores.current.sobreDestaque, ligado, aoTocar)

/** Uma escolha da caixa: o nome dela, e o toque abre a folha. */
@Composable
fun Pilula(texto: String, modifier: Modifier = Modifier, desenho: Painter? = null, cor: Color = LocalCores.current.tenue, aoTocar: () -> Unit) = Row(
    modifier.heightIn(min = 32.dp).clip(Redondo).clickable(role = Role.Button, onClick = aoTocar).padding(horizontal = 10.dp, vertical = 6.dp),
    Arrangement.spacedBy(6.dp),
    Alignment.CenterVertically,
) {
    if (desenho != null) Icon(desenho, null, Modifier.size(15.dp), Color.Unspecified)
    Escrito(texto, Letra.meta, cor = cor, linhas = 1)
}

/** O ponto de estado de uma conversa. O que está rodando respira. */
@Composable
fun Ponto(cor: Color, respira: Boolean = false, tamanho: Dp = 8.dp) {
    val alfa = if (respira) {
        val vaivem = rememberInfiniteTransition(label = "respira")
        vaivem.animateFloat(1f, 0.35f, infiniteRepeatable(tween(1100, easing = LinearEasing), RepeatMode.Reverse), label = "alfa")
    } else {
        null
    }
    Box(Modifier.size(tamanho).graphicsLayer { alpha = alfa?.value ?: 1f }.background(cor, Redondo))
}

@Composable
fun Rodando(tamanho: Dp = 16.dp, cor: Color = LocalCores.current.tenue) = CircularProgressIndicator(Modifier.size(tamanho), cor, 2.dp, Color.Transparent)

/** O desenho de um agente ou, de um que este app não conhece, o robô. */
@Composable
fun marcaDe(agente: String): Painter = painterResource(
    when (agente) {
        "claude" -> R.drawable.marca_claude
        "codex" -> R.drawable.marca_codex
        "gemini" -> R.drawable.marca_gemini
        "copilot" -> R.drawable.marca_copilot
        "cursor" -> R.drawable.marca_cursor
        "grok" -> R.drawable.marca_grok
        "kimi" -> R.drawable.marca_kimi
        "opencode" -> R.drawable.marca_opencode
        "qwen" -> R.drawable.marca_qwen
        else -> R.drawable.ic_bot
    },
)

@Composable
fun Marca(agente: String, tamanho: Dp = 16.dp) = Icon(marcaDe(agente), null, Modifier.size(tamanho), Color.Unspecified)

// ---------- a folha de baixo ----------

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Folha(titulo: String?, aoFechar: () -> Unit, conteudo: @Composable ColumnScope.() -> Unit) {
    val cores = LocalCores.current
    ModalBottomSheet(
        aoFechar,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        shape = RoundedCornerShape(topStart = 22.dp, topEnd = 22.dp),
        containerColor = cores.cartao,
        contentColor = cores.texto,
    ) {
        ConteudoDaFolha(titulo, conteudo)
    }
}

/** Separado da folha para poder ser fotografado nos testes. */
@Composable
fun ConteudoDaFolha(titulo: String?, conteudo: @Composable ColumnScope.() -> Unit) = Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).navigationBarsPadding().padding(bottom = 12.dp)) {
    if (titulo != null) Escrito(titulo, Letra.titulo, Modifier.padding(start = 20.dp, end = 20.dp, bottom = 8.dp), linhas = 2)
    conteudo()
}

@Composable
fun RotuloDaFolha(texto: String) = Escrito(texto, Letra.secao, Modifier.padding(start = 20.dp, top = 12.dp, bottom = 4.dp), cor = LocalCores.current.tenue)

@Composable
fun LinhaDaFolha(
    titulo: String,
    descricao: String? = null,
    @DrawableRes icone: Int? = null,
    marcada: Boolean = false,
    cor: Color = LocalCores.current.texto,
    aoTocar: () -> Unit,
    fim: @Composable (RowScope.() -> Unit)? = null,
) = Row(
    // O botão do fim já traz a folga dele: o desenho cai no prumo dos outros.
    Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(role = Role.Button, onClick = aoTocar)
        .padding(start = 20.dp, end = if (fim == null) 20.dp else 5.dp).padding(vertical = if (fim == null) 10.dp else 3.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    if (icone != null) {
        Icone(icone, tamanho = 19.dp, cor = if (cor == LocalCores.current.texto) LocalCores.current.tenue else cor)
        Box(Modifier.width(14.dp))
    }
    Column(Modifier.weight(1f)) {
        Escrito(titulo, Letra.linha, cor = cor, linhas = 2)
        if (!descricao.isNullOrBlank()) Escrito(descricao, Letra.meta, cor = LocalCores.current.tenue, linhas = 2)
    }
    if (marcada) Icone(R.drawable.ic_check, tamanho = 18.dp, cor = LocalCores.current.destaque)
    fim?.invoke(this)
}
