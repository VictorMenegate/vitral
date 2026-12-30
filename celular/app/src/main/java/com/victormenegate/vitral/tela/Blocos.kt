package com.victormenegate.vitral.tela

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.DisableSelection
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.victormenegate.vitral.R
import com.victormenegate.vitral.dados.Arquivo
import com.victormenegate.vitral.dados.Bloco
import com.victormenegate.vitral.dados.Foto
import com.victormenegate.vitral.dados.Miolo
import com.victormenegate.vitral.dados.Passo
import com.victormenegate.vitral.ligacao.Ligacao
import com.victormenegate.vitral.ligacao.Resposta
import org.json.JSONObject

/** Quantos passos um trabalho aberto mostra de uma vez: os últimos. */
private const val PASSOS_DE_UMA_VEZ = 60
private const val ARQUIVOS_DE_UMA_VEZ = 5

/** Um pedaço da conversa. `aoAbrir`: algo se abriu no lugar, e a conversa não deve correr para o fim. */
@Composable
fun Desenho(bloco: Bloco, chat: String, relogio: Long, ligacao: Ligacao, aoAbrir: () -> Unit) {
    val cores = LocalCores.current
    when (bloco) {
        is Bloco.Dia -> Escrito(bloco.texto, Letra.meta, Modifier.fillMaxWidth().padding(top = 22.dp, bottom = 2.dp), cor = cores.apagado, alinhado = TextAlign.Center)
        is Bloco.Nota -> if (bloco.texto.isNotBlank()) Escrito(bloco.texto, Letra.meta, Modifier.padding(top = 10.dp), cor = cores.apagado)
        is Bloco.Voce -> Sua(bloco, chat, aoAbrir)
        is Bloco.De -> DeOutro(bloco, aoAbrir)
        is Bloco.Trabalho -> LinhaDoTrabalho(bloco, chat, ligacao, aoAbrir)
        is Bloco.Resposta -> DoAgente(bloco, chat, relogio)
        is Bloco.Erro -> CartaoDoErro(bloco, aoAbrir)
        is Bloco.Plano -> Cartao(R.drawable.ic_list_checks, bloco.titulo, cor = if (bloco.aprovado) cores.verde else cores.tenue) {
            Recolhido(cores.caixa, aoAbrir = aoAbrir) { SelectionContainer { Formatado(bloco.texto, estilo = Letra.menor) } }
            bloco.mudancas?.takeIf { it.isNotBlank() }?.let { Escrito(it, Letra.menor, cor = cores.tenue) }
        }
        is Bloco.NoFundo -> Row(Modifier.padding(top = 10.dp).heightIn(min = 24.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Icone(if (bloco.erro) R.drawable.ic_triangle_alert else R.drawable.ic_circle_check, tamanho = 15.dp, cor = if (bloco.erro) cores.vermelho else cores.apagado)
            Escrito(bloco.texto, Letra.menor, Modifier.weight(1f, fill = false), cor = cores.tenue, linhas = 2)
            bloco.durou?.let { Escrito(it, Letra.meta, cor = cores.apagado, linhas = 1) }
        }
        is Bloco.Revisao -> Cartao(null, bloco.de, agente = bloco.agente) {
            Recolhido(cores.caixa, aoAbrir = aoAbrir) { SelectionContainer { Formatado(bloco.texto, estilo = Letra.menor) } }
        }
    }
}

/** A sua mensagem: o balão azul, com as imagens em cima. */
@Composable
private fun Sua(bloco: Bloco.Voce, chat: String, aoAbrir: () -> Unit) {
    val cores = LocalCores.current
    val ver = LocalVerFoto.current
    Column(Modifier.fillMaxWidth().padding(top = 18.dp, start = 36.dp, bottom = 4.dp), Arrangement.spacedBy(6.dp), Alignment.End) {
        val fotos = bloco.anexos.withIndex().filter { it.value.imagem }.map { Foto(bloco.item, it.index) }
        if (fotos.isNotEmpty()) {
            Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(6.dp)) {
                val lado = if (fotos.size == 1) 168.dp else 104.dp
                fotos.forEach { foto -> FotoDoPc(chat, foto, 640, Modifier.size(lado).clip(CantoDaPeca)) { ver(chat, foto) } }
            }
        }
        bloco.anexos.filterNot { it.imagem }.forEach { ChipDoAnexo(it.nome) }
        if (bloco.texto.isNotBlank()) {
            Column(Modifier.widthIn(max = 560.dp).clip(CantoDoCartao).background(cores.selecao).padding(horizontal = 14.dp, vertical = 10.dp)) {
                bloco.reforco?.let { Escrito(it, Letra.meta, cor = cores.espera, linhas = 1) }
                Recolhido(cores.selecao, aoAbrir = aoAbrir) { SelectionContainer { Text(bloco.texto, color = cores.balao, style = Letra.corpo) } }
            }
        }
    }
}

@Composable
fun ChipDoAnexo(nome: String, modifier: Modifier = Modifier) = Row(
    modifier.widthIn(max = 260.dp).clip(CantoDaPeca).background(LocalCores.current.caixa).padding(horizontal = 12.dp, vertical = 9.dp),
    Arrangement.spacedBy(8.dp),
    Alignment.CenterVertically,
) {
    Icone(R.drawable.ic_file, tamanho = 16.dp)
    Text(nome, color = LocalCores.current.texto, style = Letra.menor, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
}

/** O recado de outra conversa ou de um bot, do lado de quem responde. */
@Composable
private fun DeOutro(bloco: Bloco.De, aoAbrir: () -> Unit) = Cartao(R.drawable.ic_corner_down_right, bloco.de) {
    Recolhido(LocalCores.current.caixa, 160.dp, aoAbrir) { SelectionContainer { Formatado(bloco.texto, estilo = Letra.menor) } }
}

@Composable
private fun DoAgente(bloco: Bloco.Resposta, chat: String, relogio: Long) {
    val cores = LocalCores.current
    val ver = LocalVerFoto.current
    Column(Modifier.fillMaxWidth().padding(top = 10.dp)) {
        SelectionContainer { Formatado(bloco.texto) }
        bloco.imagens.forEach { foto ->
            FotoDoPc(chat, foto, 1200, Modifier.padding(top = 10.dp).fillMaxWidth().height(220.dp).clip(CantoDaPeca), ContentScale.Fit) { ver(chat, foto) }
        }
        if (bloco.fim) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (bloco.em > 0) Escrito(hora(bloco.em, relogio), Letra.meta, cor = cores.apagado)
                Copiar(bloco.texto)
            }
        }
    }
}

// ---------- o trabalho ----------

@Composable
private fun LinhaDoTrabalho(bloco: Bloco.Trabalho, chat: String, ligacao: Ligacao, aoAbrir: () -> Unit) {
    val cores = LocalCores.current
    val ver = LocalVerFoto.current
    var aberto by rememberSaveable { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().padding(top = 8.dp)) {
        Row(
            Modifier.clip(CantoDaPeca).clickable(role = Role.Button) {
                if (!aberto) aoAbrir()
                aberto = !aberto
            }.heightIn(min = 40.dp).padding(vertical = 6.dp),
            Arrangement.spacedBy(8.dp),
            Alignment.CenterVertically,
        ) {
            if (bloco.vivo) Rodando(13.dp)
            val texto = remember(bloco.texto, bloco.vermelhos, cores) { comVermelhos(bloco.texto, bloco.vermelhos, cores) }
            Text(texto, Modifier.weight(1f, fill = false), color = cores.tenue, style = Letra.menor, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Icone(R.drawable.ic_chevron_right, Modifier.rotate(if (aberto) 90f else 0f), 15.dp, cores.apagado)
        }
        if (aberto) Passos(bloco, chat, ligacao)
        if (bloco.arquivos.isNotEmpty()) Arquivos(bloco.arquivos)
        if (bloco.imagens.isNotEmpty()) {
            Row(Modifier.padding(top = 8.dp).horizontalScroll(rememberScrollState()), Arrangement.spacedBy(6.dp)) {
                bloco.imagens.forEach { foto -> FotoDoPc(chat, foto, 640, Modifier.size(width = 148.dp, height = 104.dp).clip(CantoDaPeca)) { ver(chat, foto) } }
            }
        }
    }
}

/** Os arquivos que a resposta mudou, com o que entrou e o que saiu. */
@Composable
private fun Arquivos(arquivos: List<Arquivo>) {
    val cores = LocalCores.current
    var todos by rememberSaveable { mutableStateOf(false) }
    Trilho {
        (if (todos) arquivos else arquivos.take(ARQUIVOS_DE_UMA_VEZ)).forEach { arquivo ->
            Row(Modifier.heightIn(min = 26.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Text(arquivo.nome, Modifier.weight(1f, fill = false), color = cores.tenue, style = Letra.codigo, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                Text(contagem(arquivo, cores), style = Letra.codigo, maxLines = 1)
            }
        }
        val sobram = arquivos.size - ARQUIVOS_DE_UMA_VEZ
        if (!todos && sobram > 0) Acao(pluralStringResource(R.plurals.mais_arquivos, sobram, sobram), cores.tenue) { todos = true }
    }
}

private fun contagem(arquivo: Arquivo, cores: Cores): AnnotatedString = buildAnnotatedString {
    if (arquivo.mais > 0) withStyle(SpanStyle(cores.verde)) { append("+${arquivo.mais}") }
    if (arquivo.menos > 0) withStyle(SpanStyle(cores.vermelho)) { append(if (arquivo.mais > 0) " −${arquivo.menos}" else "−${arquivo.menos}") }
}

/** O recuo com um fio à esquerda, para o que pertence à linha de cima. */
@Composable
private fun Trilho(conteudo: @Composable () -> Unit) = Row(Modifier.padding(start = 6.dp, top = 2.dp).height(IntrinsicSize.Min)) {
    Box(Modifier.width(1.dp).fillMaxHeight().background(LocalCores.current.borda))
    Column(Modifier.padding(start = 14.dp)) { conteudo() }
}

/** Os passos de um trabalho aberto, que o computador manda na hora. */
@Composable
private fun Passos(bloco: Bloco.Trabalho, chat: String, ligacao: Ligacao) {
    val cores = LocalCores.current
    var passos by remember { mutableStateOf<List<Passo>?>(null) }
    var falhou by remember { mutableStateOf(false) }
    var tentativa by remember { mutableStateOf(0) }
    var todos by remember { mutableStateOf(false) }
    LaunchedEffect(bloco.de, bloco.ate, bloco.texto, bloco.vivo, tentativa) {
        val veio = ligacao.pedir(JSONObject().put("q", "passos").put("chat", chat).put("de", bloco.de).put("ate", bloco.ate))
        if (veio is Resposta.Veio) passos = Passo.lista(veio.lista)
        falhou = veio !is Resposta.Veio
    }
    Trilho {
        val prontos = passos
        when {
            prontos != null -> {
                val escondidos = if (todos) 0 else (prontos.size - PASSOS_DE_UMA_VEZ).coerceAtLeast(0)
                if (escondidos > 0) Acao(pluralStringResource(R.plurals.passos_anteriores, escondidos, escondidos), cores.tenue) { todos = true }
                prontos.drop(escondidos).forEach { LinhaDoPasso(it, chat, ligacao) }
            }
            falhou -> Acao(stringResource(R.string.tentar_de_novo)) { tentativa++ }
            else -> Box(Modifier.padding(10.dp)) { Rodando(14.dp) }
        }
    }
}

@Composable
private fun LinhaDoPasso(passo: Passo, chat: String, ligacao: Ligacao) {
    val cores = LocalCores.current
    if (passo.fala != null) {
        SelectionContainer { Formatado(passo.fala, Modifier.padding(vertical = 6.dp), Letra.menor) }
        return
    }
    var aberto by rememberSaveable(passo.i) { mutableStateOf(false) }
    Column {
        Row(
            Modifier.fillMaxWidth().clip(CantoDaPeca).clickable(passo.abre, role = Role.Button) { aberto = !aberto }.heightIn(min = 34.dp).padding(vertical = 5.dp),
            Arrangement.spacedBy(8.dp),
            Alignment.CenterVertically,
        ) {
            if (passo.roda) Rodando(12.dp)
            Escrito(passo.texto, Letra.menor, Modifier.weight(1f, fill = false), cor = if (passo.erro) cores.vermelho else cores.tenue, linhas = if (aberto) 8 else 2)
            passo.durou?.let { Escrito(it, Letra.meta, cor = cores.apagado, linhas = 1) }
        }
        if (aberto) DentroDoPasso(passo.i, chat, ligacao)
    }
}

/** O que o passo pediu e o que voltou, em letra de código. */
@Composable
private fun DentroDoPasso(i: Int, chat: String, ligacao: Ligacao) {
    val cores = LocalCores.current
    val ver = LocalVerFoto.current
    var miolo by remember { mutableStateOf<Miolo?>(null) }
    var falha by remember { mutableStateOf<String?>(null) }
    val sem = stringResource(R.string.sem_conexao)
    LaunchedEffect(i) {
        when (val veio = ligacao.pedir(JSONObject().put("q", "passo").put("chat", chat).put("i", i))) {
            is Resposta.Veio -> miolo = Miolo.de(veio.json)
            is Resposta.Recusou -> falha = veio.motivo
            Resposta.SemConexao -> falha = sem
        }
    }
    Column(Modifier.fillMaxWidth().padding(bottom = 8.dp), Arrangement.spacedBy(6.dp)) {
        falha?.let { Escrito(it, Letra.meta, cor = cores.vermelho) }
        val dentro = miolo
        if (dentro == null) {
            if (falha == null) Rodando(12.dp)
            return@Column
        }
        dentro.detalhe?.takeIf { it.isNotBlank() }?.let { CaixaDeCodigo(if (dentro.diff) doDiff(it, cores) else AnnotatedString(it), it) }
        dentro.resultado?.takeIf { it.isNotBlank() }?.let { CaixaDeCodigo(AnnotatedString(it), it, if (dentro.erro) cores.vermelho else cores.tenue) }
        dentro.imagens.forEach { foto -> FotoDoPc(chat, foto, 1200, Modifier.fillMaxWidth().height(190.dp).clip(CantoDaPeca), ContentScale.Fit) { ver(chat, foto) } }
    }
}

/** As linhas de um diff, cada uma na cor do sinal. */
fun doDiff(texto: String, cores: Cores): AnnotatedString = buildAnnotatedString {
    texto.lineSequence().forEachIndexed { i, linha ->
        if (i > 0) append('\n')
        val cor = when {
            linha.startsWith("+") -> cores.verde
            linha.startsWith("-") -> cores.vermelho
            else -> cores.tenue
        }
        withStyle(SpanStyle(cor)) { append(linha) }
    }
}

/** Código ou saída de um comando: quebra a linha (na tela estreita, rolar para o lado cansa) e
 * mostra o começo do que é comprido. */
@Composable
private fun CaixaDeCodigo(texto: AnnotatedString, copia: String, cor: Color = LocalCores.current.texto) {
    val fundo = LocalCores.current.caixa
    Box(Modifier.fillMaxWidth().clip(CantoDaPeca).background(fundo)) {
        Box(Modifier.padding(start = 12.dp, end = 40.dp, top = 10.dp, bottom = 10.dp)) {
            Recolhido(fundo, 180.dp) { SelectionContainer { Text(texto, color = cor, style = Letra.codigo) } }
        }
        DisableSelection { Copiar(copia, Modifier.align(Alignment.TopEnd)) }
    }
}

// ---------- os cartões ----------

@Composable
private fun Cartao(icone: Int?, titulo: String, agente: String? = null, cor: Color = LocalCores.current.tenue, conteudo: @Composable () -> Unit) = Column(
    Modifier.fillMaxWidth().padding(top = 12.dp).clip(CantoDoCartao).background(LocalCores.current.caixa).padding(14.dp),
    Arrangement.spacedBy(8.dp),
) {
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        if (icone != null) Icone(icone, tamanho = 16.dp, cor = cor) else if (agente != null) Marca(agente)
        Escrito(titulo, Letra.rotulo, linhas = 2)
    }
    conteudo()
}

@Composable
private fun CartaoDoErro(bloco: Bloco.Erro, aoAbrir: () -> Unit) {
    val cores = LocalCores.current
    var aberto by rememberSaveable { mutableStateOf(false) }
    Cartao(R.drawable.ic_triangle_alert, bloco.titulo, cor = cores.vermelho) {
        if (bloco.texto.isNotBlank()) SelectionContainer { Escrito(bloco.texto, Letra.menor, cor = cores.tenue) }
        val cru = bloco.cru?.takeIf { it.isNotBlank() } ?: return@Cartao
        if (aberto) {
            SelectionContainer { Escrito(cru, Letra.codigo, cor = cores.tenue) }
        } else {
            Acao(stringResource(R.string.detalhes), cores.tenue, NoPrumo) {
                aoAbrir()
                aberto = true
            }
        }
    }
}

/** O conteúdo comprido mostra o começo, com o fim sumindo no fundo, e um toque mostra tudo. */
@Composable
fun Recolhido(fundo: Color, maximo: Dp = 280.dp, aoAbrir: () -> Unit = {}, conteudo: @Composable () -> Unit) {
    var aberto by rememberSaveable { mutableStateOf(false) }
    var passa by remember { mutableStateOf(false) }
    val limite = with(LocalDensity.current) { maximo.roundToPx() }
    Column(Modifier.animateContentSize()) {
        Box(
            Modifier.clipToBounds().layout { medida, limites ->
                val peca = medida.measure(limites.copy(minHeight = 0, maxHeight = Constraints.Infinity))
                // O que passa por pouco aparece inteiro: esconder duas linhas não poupa nada.
                val cabe = peca.height <= limite * 5 / 4
                passa = !cabe
                layout(peca.width, if (aberto || cabe) peca.height else limite) { peca.place(0, 0) }
            }.drawWithContent {
                drawContent()
                if (passa && !aberto) drawRect(Brush.verticalGradient(listOf(Color.Transparent, fundo), startY = size.height - 56.dp.toPx(), endY = size.height))
            },
        ) { conteudo() }
        if (passa) {
            DisableSelection {
                Acao(stringResource(if (aberto) R.string.mostrar_menos else R.string.mostrar_tudo), modifier = NoPrumo) {
                    if (!aberto) aoAbrir()
                    aberto = !aberto
                }
            }
        }
    }
}
