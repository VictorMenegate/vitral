package com.victormenegate.vitral.tela

import android.content.ClipData
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.DisableSelection
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withAnnotation
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import com.victormenegate.vitral.R
import kotlinx.coroutines.launch
import org.commonmark.ext.gfm.tables.TableBlock
import org.commonmark.ext.gfm.tables.TableCell
import org.commonmark.ext.gfm.tables.TableRow
import org.commonmark.ext.gfm.tables.TablesExtension
import org.commonmark.node.BlockQuote
import org.commonmark.node.BulletList
import org.commonmark.node.Code
import org.commonmark.node.Emphasis
import org.commonmark.node.FencedCodeBlock
import org.commonmark.node.HardLineBreak
import org.commonmark.node.Heading
import org.commonmark.node.HtmlBlock
import org.commonmark.node.HtmlInline
import org.commonmark.node.Image
import org.commonmark.node.IndentedCodeBlock
import org.commonmark.node.Link
import org.commonmark.node.Node
import org.commonmark.node.OrderedList
import org.commonmark.node.Paragraph
import org.commonmark.node.SoftLineBreak
import org.commonmark.node.StrongEmphasis
import org.commonmark.node.ThematicBreak
import org.commonmark.parser.Parser

/** Uma parte de um texto em Markdown, pronta para desenhar. */
@Immutable
sealed interface Parte {
    data class Paragrafo(val texto: AnnotatedString) : Parte
    data class Titulo(val nivel: Int, val texto: AnnotatedString) : Parte
    data class Codigo(val texto: String, val lingua: String) : Parte
    data class Lista(val marcas: List<String>, val itens: List<List<Parte>>) : Parte
    data class Citacao(val partes: List<Parte>) : Parte
    /** `lados`: para onde cada coluna se encosta. */
    data class Tabela(val linhas: List<List<AnnotatedString>>, val lados: List<TextAlign>) : Parte
    data object Fio : Parte
}

/** Onde há código no meio de um texto: a pastilha dele é desenhada por `Corrido`. */
private const val CODIGO = "codigo"

/** O tamanho da letra de código ao lado da do texto. */
private const val LETRA_DO_CODIGO = 0.87f

private val leitor: Parser = Parser.builder().extensions(listOf(TablesExtension.create())).build()

private fun Node.filhos(): Sequence<Node> = generateSequence(firstChild) { it.next }

fun partesDe(texto: String, cores: Cores): List<Parte> = partes(leitor.parse(texto), cores)

private fun partes(no: Node, cores: Cores): List<Parte> = no.filhos().mapNotNull { filho ->
    when (filho) {
        is Paragraph -> escrito(filho, cores).takeIf { it.text.isNotBlank() }?.let(Parte::Paragrafo)
        is Heading -> Parte.Titulo(filho.level, escrito(filho, cores))
        is FencedCodeBlock -> Parte.Codigo(filho.literal.trimEnd('\n'), filho.info.orEmpty().substringBefore(' '))
        is IndentedCodeBlock -> Parte.Codigo(filho.literal.trimEnd('\n'), "")
        is BulletList -> Parte.Lista(filho.filhos().map { "•" }.toList(), filho.filhos().map { partes(it, cores) }.toList())
        is OrderedList -> {
            val comeco = filho.markerStartNumber ?: 1
            Parte.Lista(filho.filhos().mapIndexed { i, _ -> "${comeco + i}." }.toList(), filho.filhos().map { partes(it, cores) }.toList())
        }
        is BlockQuote -> Parte.Citacao(partes(filho, cores))
        is ThematicBreak -> Parte.Fio
        is HtmlBlock -> Parte.Paragrafo(AnnotatedString(filho.literal))
        is TableBlock -> {
            val linhas = filho.filhos().flatMap { it.filhos() }.filterIsInstance<TableRow>()
            val lados = linhas.firstOrNull()?.filhos().orEmpty().filterIsInstance<TableCell>().map { celula ->
                when (celula.alignment) {
                    TableCell.Alignment.RIGHT -> TextAlign.End
                    TableCell.Alignment.CENTER -> TextAlign.Center
                    else -> TextAlign.Start
                }
            }
            Parte.Tabela(linhas.map { l -> l.filhos().filterIsInstance<TableCell>().map { escrito(it, cores) }.toList() }.toList(), lados.toList())
        }
        else -> null
    }
}.toList()

private fun escrito(no: Node, cores: Cores): AnnotatedString {
    val texto = buildAnnotatedString { dentro(no, cores) }
    val codigos = texto.getStringAnnotations(CODIGO, 0, texto.length)
    if (codigos.isEmpty()) return texto
    // A pastilha passa um pouco do código: as letras de antes e de depois abrem o lugar dela. Um espaço
    // a mais no texto iria junto na hora de copiar.
    return buildAnnotatedString {
        append(texto)
        for (codigo in codigos) {
            if (codigo.start > 0) addStyle(SpanStyle(letterSpacing = 0.26.em), codigo.start - 1, codigo.start)
            if (codigo.end < texto.length) addStyle(SpanStyle(letterSpacing = 0.32.em), codigo.end, codigo.end + 1)
        }
    }
}

private fun AnnotatedString.Builder.dentro(no: Node, cores: Cores) {
    for (filho in no.filhos()) {
        when (filho) {
            is org.commonmark.node.Text -> append(filho.literal)
            is Code -> withAnnotation(CODIGO, "") { withStyle(SpanStyle(fontFamily = Mono, fontSize = LETRA_DO_CODIGO.em)) { append(filho.literal) } }
            is StrongEmphasis -> withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { dentro(filho, cores) }
            is Emphasis -> withStyle(SpanStyle(fontStyle = FontStyle.Italic)) { dentro(filho, cores) }
            is SoftLineBreak -> append(' ')
            is HardLineBreak -> append('\n')
            is HtmlInline -> append(filho.literal)
            // As imagens que existem vêm à parte (`Resposta.imagens`).
            is Image -> dentro(filho, cores)
            is Link -> {
                val estilo = SpanStyle(color = cores.espera, textDecoration = TextDecoration.None)
                val fora = filho.destination.startsWith("https://") || filho.destination.startsWith("http://") || filho.destination.startsWith("mailto:")
                // O caminho de um arquivo do computador não abre nada aqui.
                if (fora) withLink(LinkAnnotation.Url(filho.destination, TextLinkStyles(estilo))) { dentro(filho, cores) } else withStyle(estilo) { dentro(filho, cores) }
            }
            else -> dentro(filho, cores)
        }
    }
}

/** Um texto corrido, com o código do meio dele numa pastilha de cantos redondos, linha por linha. */
@Composable
private fun Corrido(texto: AnnotatedString, modifier: Modifier = Modifier, estilo: TextStyle, cor: Color, alinhado: TextAlign? = null) {
    val fundo = LocalCores.current.elevado
    val codigos = remember(texto) { texto.getStringAnnotations(CODIGO, 0, texto.length) }
    var medido by remember { mutableStateOf<TextLayoutResult?>(null) }
    val pastilhas = if (codigos.isEmpty()) {
        Modifier
    } else {
        Modifier.drawBehind {
            // O texto pode ter mudado depois da última medida.
            val linhas = medido?.takeIf { it.layoutInput.text == texto } ?: return@drawBehind
            val letra = estilo.fontSize.toPx() * LETRA_DO_CODIGO
            for (codigo in codigos) {
                val ultima = linhas.getLineForOffset(codigo.end - 1)
                for (linha in linhas.getLineForOffset(codigo.start)..ultima) {
                    val primeiro = maxOf(codigo.start, linhas.getLineStart(linha))
                    val fim = minOf(codigo.end, linhas.getLineEnd(linha, visibleEnd = true)) - 1
                    if (fim < primeiro) continue
                    val de = linhas.getBoundingBox(primeiro).left - 3.dp.toPx()
                    val ate = linhas.getBoundingBox(fim).right + 3.dp.toPx()
                    drawRoundRect(fundo, Offset(de, linhas.getLineBaseline(linha) - letra * 1.12f), Size(ate - de, letra * 1.5f), CornerRadius(letra * 0.38f))
                }
            }
        }
    }
    Text(texto, modifier.then(pastilhas), color = cor, style = estilo, textAlign = alinhado, onTextLayout = { medido = it })
}

/** Um texto do agente, com os títulos, as listas, o código e as tabelas dele. */
@Composable
fun Formatado(texto: String, modifier: Modifier = Modifier, estilo: TextStyle = Letra.corpo, cor: Color = LocalCores.current.texto) {
    val cores = LocalCores.current
    val partes = remember(texto, cores) { partesDe(texto, cores) }
    Partes(partes, modifier, estilo, cor)
}

@Composable
private fun Partes(partes: List<Parte>, modifier: Modifier, estilo: TextStyle, cor: Color) {
    val cores = LocalCores.current
    Column(modifier, Arrangement.spacedBy(10.dp)) {
        for (parte in partes) {
            when (parte) {
                is Parte.Paragrafo -> Corrido(parte.texto, estilo = estilo, cor = cor)
                is Parte.Titulo -> Corrido(parte.texto, Modifier.padding(top = 4.dp), if (parte.nivel <= 2) Letra.titulo.copy(fontSize = Letra.titulo.fontSize * 1.08f) else Letra.titulo, cor)
                is Parte.Codigo -> Bloco(parte)
                is Parte.Lista -> Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    parte.itens.forEachIndexed { i, item ->
                        Row {
                            Text(parte.marcas[i], Modifier.widthIn(min = 18.dp).padding(end = 6.dp), color = cores.tenue, style = estilo)
                            Partes(item, Modifier.weight(1f), estilo, cor)
                        }
                    }
                }
                is Parte.Citacao -> Row(Modifier.height(IntrinsicSize.Min)) {
                    Box(Modifier.width(3.dp).fillMaxHeight().clip(Redondo).background(cores.elevado))
                    Partes(parte.partes, Modifier.padding(start = 12.dp), estilo, cores.tenue)
                }
                is Parte.Tabela -> Tabela(parte)
                Parte.Fio -> Box(Modifier.fillMaxWidth().padding(vertical = 4.dp).height(1.dp).background(cores.borda))
            }
        }
    }
}

/** Um bloco de código: rola para o lado, e o botão copia tudo. */
@Composable
private fun Bloco(parte: Parte.Codigo) {
    val cores = LocalCores.current
    Column(Modifier.fillMaxWidth().clip(CantoDaPeca).background(cores.caixa)) {
        DisableSelection {
            Row(Modifier.fillMaxWidth().padding(start = 12.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                Escrito(parte.lingua, Letra.meta, Modifier.weight(1f), cor = cores.apagado, linhas = 1)
                Copiar(parte.texto)
            }
        }
        Box(Modifier.horizontalScroll(rememberScrollState()).padding(start = 12.dp, end = 12.dp, bottom = 12.dp)) {
            Text(remember(parte, cores) { realce(parte.texto, parte.lingua, cores) }, color = cores.texto, style = Letra.codigo, softWrap = false)
        }
    }
}

/** Copia `texto`; por um instante, o desenho diz que copiou. */
@Composable
fun Copiar(texto: String, modifier: Modifier = Modifier) {
    val area = LocalClipboard.current
    val escopo = rememberCoroutineScope()
    var copiado by remember(texto) { mutableStateOf(false) }
    BotaoIcone(
        if (copiado) R.drawable.ic_check else R.drawable.ic_copy,
        stringResource(if (copiado) R.string.copiado else R.string.copiar),
        modifier,
        cor = LocalCores.current.apagado,
        tamanho = 16.dp,
    ) {
        escopo.launch {
            area.setClipEntry(ClipEntry(ClipData.newPlainText("Vitral", texto)))
            copiado = true
            kotlinx.coroutines.delay(1500)
            copiado = false
        }
    }
}

/** A tabela rola para o lado; as colunas têm a largura do que há nelas, até um limite. */
@Composable
private fun Tabela(tabela: Parte.Tabela) {
    val cores = LocalCores.current
    val colunas = tabela.linhas.maxOfOrNull { it.size } ?: return
    if (colunas == 0) return
    var alturas by remember(tabela) { mutableStateOf(IntArray(0)) }
    Box(Modifier.horizontalScroll(rememberScrollState())) {
        Layout(
            content = {
                tabela.linhas.forEachIndexed { i, linha ->
                    val (estilo, cor) = if (i == 0) Letra.menor.copy(fontWeight = FontWeight.SemiBold) to cores.texto else Letra.menor to cores.tenue
                    repeat(colunas) { c -> Corrido(linha.getOrNull(c) ?: AnnotatedString(""), Modifier.padding(end = 18.dp, top = 7.dp, bottom = 7.dp), estilo, cor, tabela.lados.getOrNull(c)) }
                }
            },
            modifier = Modifier.drawBehind {
                var y = 0f
                for (altura in alturas.dropLast(1)) {
                    y += altura
                    drawLine(cores.borda, Offset(0f, y), Offset(size.width, y), 1.dp.toPx())
                }
            },
        ) { medidas, _ ->
            val celulas = medidas.map { it.measure(Constraints(maxWidth = 260.dp.roundToPx())) }
            val larguras = IntArray(colunas) { c -> celulas.filterIndexed { i, _ -> i % colunas == c }.maxOf { it.width } }
            val altas = IntArray(tabela.linhas.size) { l -> (0 until colunas).maxOf { celulas[l * colunas + it].height } }
            alturas = altas
            layout(larguras.sum(), altas.sum()) {
                var y = 0
                for (l in altas.indices) {
                    var x = 0
                    for (c in 0 until colunas) {
                        val celula = celulas[l * colunas + c]
                        val sobra = when (tabela.lados.getOrNull(c)) {
                            TextAlign.End -> larguras[c] - celula.width
                            TextAlign.Center -> (larguras[c] - celula.width) / 2
                            else -> 0
                        }
                        celula.place(x + sobra, y)
                        x += larguras[c]
                    }
                    y += altas[l]
                }
            }
        }
    }
}
