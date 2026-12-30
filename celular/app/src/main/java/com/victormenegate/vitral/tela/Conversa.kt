package com.victormenegate.vitral.tela

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import com.victormenegate.vitral.R
import com.victormenegate.vitral.dados.Andamento
import com.victormenegate.vitral.dados.Bloco
import com.victormenegate.vitral.dados.Conversa
import com.victormenegate.vitral.dados.Guarda
import com.victormenegate.vitral.dados.Linha
import com.victormenegate.vitral.dados.NaFila
import com.victormenegate.vitral.dados.PorMandar
import com.victormenegate.vitral.ligacao.Ligacao
import com.victormenegate.vitral.ligacao.Rede
import com.victormenegate.vitral.ligacao.Vista
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Um valor que a tela guarda sem se refazer quando ele muda. */
private class Guardado<T>(var valor: T)

/**
 * Uma conversa. `numero`: a da mensagem deste celular de que ela nasceu; com `chat` nulo, ela ainda
 * está nascendo no computador.
 */
@Composable
fun TelaDaConversa(chat: String?, numero: String?, vista: Vista, guarda: Guarda, ligacao: Ligacao, noTopo: Boolean, aoVoltar: () -> Unit) {
    val contexto = LocalContext.current
    val escopo = rememberCoroutineScope()
    // A que está saindo da tela continua com o que mostrava.
    val vista0 = remember { Guardado<Conversa?>(null) }
    val conversa = (vista.conversa?.takeIf { it.chat == chat } ?: vista0.valor?.takeIf { it.chat == chat }).also { vista0.valor = it }
    // E a mensagem de que ela nasceu fica até a conversa chegar com ela.
    val primeira = remember { Guardado<PorMandar?>(null) }
    val esperam = vista.porMandar.filter { if (chat != null) it.chat == chat else it.n == numero }
    if (numero != null) esperam.find { it.n == numero }?.let { primeira.valor = it }
    val nasceu = chat != null || numero in vista.nascidas
    val porMandar = esperam.ifEmpty { listOfNotNull(primeira.valor.takeIf { nasceu && (conversa == null || conversa.blocos.isEmpty()) }) }
    var folha by remember { mutableStateOf(false) }

    val sumiu = stringResource(R.string.conversa_sumiu)
    LaunchedEffect(vista.sumiu) {
        if (noTopo && chat != null && vista.sumiu == chat) {
            avisar(contexto, sumiu)
            aoVoltar()
        }
    }
    // Quem apagou a primeira mensagem não tem mais o que ver aqui. A que esta tela ainda não viu pode
    // estar a caminho da fila: num celular ocupado, a tela aparece antes dela.
    val semNada = !nasceu && esperam.isEmpty()
    LaunchedEffect(semNada) {
        if (!semNada) return@LaunchedEffect
        if (primeira.valor == null) delay(3.seconds)
        if (noTopo) aoVoltar()
    }

    fun fazer(acao: String, vararg campos: Pair<String, Any?>) {
        if (chat != null) escopo.launch { ligacao.fazer(chat, acao, *campos)?.let { avisar(contexto, it) } }
    }

    val cabeca = conversa?.cabeca
    val linha = vista.linhas.find { it.id == chat }
    Column(Modifier.fillMaxSize().luzDeBaixo(LocalCores.current.destaque)) {
        Topo {
            BotaoIcone(R.drawable.ic_arrow_left, stringResource(R.string.voltar), aoTocar = aoVoltar)
            Column(Modifier.weight(1f).padding(horizontal = 4.dp, vertical = 6.dp)) {
                Escrito(cabeca?.titulo ?: linha?.titulo ?: stringResource(R.string.nova_conversa), Letra.titulo, linhas = 1)
                val pasta = cabeca?.pasta ?: linha?.pasta
                if (!pasta.isNullOrEmpty()) Escrito(pasta, Letra.meta, cor = LocalCores.current.apagado, linhas = 1)
            }
            if (chat != null) BotaoIcone(R.drawable.ic_ellipsis_vertical, stringResource(R.string.mais_opcoes)) { folha = true }
        }
        FaixaDaRede(vista.rede, ligacao::tentar, curta = true)
        Mensagens(chat, conversa, porMandar, vista, ligacao, ::fazer, Modifier.weight(1f))
        Column(Modifier.imePadding().navigationBarsPadding().padding(start = 8.dp, end = 8.dp, bottom = 8.dp), Arrangement.spacedBy(8.dp)) {
            val pedidos = cabeca?.pedidos.orEmpty()
            if (chat != null && pedidos.isNotEmpty()) CartaoDoPedido(pedidos.first(), pedidos.size, chat, ligacao)
            CaixaDaConversa(chat, cabeca, vista, guarda, ligacao)
        }
    }
    if (folha && chat != null) {
        val dela = linha ?: Linha(chat, cabeca?.titulo.orEmpty(), 0, "", 0, "", cabeca?.fixada == true, cabeca?.arquivada == true, null, null, null, null, null)
        FolhaDaConversa(dela, ligacao, escopo) { folha = false }
    }
}

/** A luz azul de baixo, atrás da caixa, como na janela do computador. */
fun Modifier.luzDeBaixo(cor: Color) = drawBehind {
    val raio = size.width * 0.9f
    drawCircle(Brush.radialGradient(listOf(cor.copy(alpha = 0.34f), Color.Transparent), Offset(size.width / 2, size.height + raio * 0.45f), raio), raio, Offset(size.width / 2, size.height + raio * 0.45f))
}

private const val ANTES = "antes"

@Composable
private fun Mensagens(
    chat: String?,
    conversa: Conversa?,
    porMandar: List<PorMandar>,
    vista: Vista,
    ligacao: Ligacao,
    fazer: (String, Array<out Pair<String, Any?>>) -> Unit,
    modifier: Modifier,
) {
    val cores = LocalCores.current
    val escopo = rememberCoroutineScope()
    val lista = rememberLazyListState()
    val grude = remember(lista) { Grude(lista) }
    val blocos = conversa?.blocos.orEmpty()
    val cabeca = conversa?.cabeca
    val antes = conversa?.antes == true

    grude.Acompanhar(blocos, antes)
    if (antes) {
        val pedidas = remember { Guardado<String?>(null) }
        val primeira by rememberUpdatedState(blocos.firstOrNull()?.chave)
        LaunchedEffect(lista, vista.rede == Rede.Ligada) {
            // Uma vez por começo: pedir de novo o que já vem não adianta nada.
            snapshotFlow { lista.firstVisibleItemIndex == 0 && lista.layoutInfo.totalItemsCount > 1 && !grude.preso }.collect { noAlto ->
                if (noAlto && pedidas.valor != primeira) {
                    pedidas.valor = primeira
                    ligacao.antes()
                }
            }
        }
    }
    Lido(chat, conversa, lista, ligacao)
    // Quem manda quer ver a própria mensagem, mesmo que estivesse lendo mais acima.
    val mandada = porMandar.lastOrNull()?.n
    LaunchedEffect(mandada) { if (mandada != null) grude.prender() }

    Box(modifier) {
        if (conversa == null && porMandar.isEmpty()) {
            Box(Modifier.fillMaxSize(), Alignment.Center) { if (vista.rede.vem) Rodando(22.dp) }
        }
        LazyColumn(Modifier.fillMaxSize(), lista, PaddingValues(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 12.dp)) {
            if (antes) item(ANTES, ANTES) { Box(Modifier.fillMaxWidth().padding(14.dp), Alignment.Center) { Rodando(16.dp) } }
            items(blocos, Bloco::chave, { it::class }) { bloco -> Desenho(bloco, chat.orEmpty(), vista.relogio, ligacao, grude::soltar) }
            val vivo = conversa?.vivo.orEmpty()
            if (vivo.isNotEmpty()) item("vivo", "vivo") { Formatado(vivo, Modifier.padding(top = 10.dp)) }
            // O trabalho que roda e o texto que se escreve já dizem o que ela faz.
            val jaSeVe = vivo.isNotEmpty() || (blocos.findLast { it is Bloco.Trabalho } as? Bloco.Trabalho)?.vivo == true
            cabeca?.andamento?.takeUnless { it.tipo == Andamento.Tipo.Espera || it.tipo == Andamento.Tipo.Roda && jaSeVe }?.let {
                item("estado", "estado") { LinhaDoAndamento(it, vista.relogio) { acao -> fazer(acao, emptyArray()) } }
            }
            items(cabeca?.fila.orEmpty(), { "f${it.i}-${it.texto.hashCode()}" }, { "fila" }) { LinhaDaFila(it, fazer) }
            items(porMandar, { "p${it.n}" }, { "porMandar" }) { BalaoPorMandar(it, vista.rede, ligacao) }
            // O fim de verdade: rolar até ele é rolar até embaixo.
            item("fim", "fim") { Spacer(Modifier.height(1.dp)) }
        }
        AnimatedVisibility(!grude.preso && lista.canScrollForward, Modifier.align(Alignment.BottomCenter).padding(bottom = 10.dp), enter = fadeIn(), exit = fadeOut()) {
            Box(Modifier.size(40.dp).clip(Redondo).background(cores.elevado).clickable(role = Role.Button) { escopo.launch { grude.irAoFim() } }, Alignment.Center) {
                Icone(R.drawable.ic_chevron_down, tamanho = 20.dp, cor = cores.texto, descricao = stringResource(R.string.ir_ao_fim))
            }
        }
    }
}

/**
 * A conversa presa no fim: enquanto a pessoa está embaixo, o que chega empurra o resto para cima; com
 * ela lendo mais acima, nada se mexe. As mensagens anteriores entram sem tirar do lugar o que se lê.
 */
class Grude(private val lista: LazyListState) {
    var preso by mutableStateOf(true)
        private set
    private var primeiro: String? = null

    fun soltar() {
        preso = false
    }

    fun prender() {
        preso = true
        colar()
    }

    suspend fun irAoFim() {
        lista.animateScrollToItem((lista.layoutInfo.totalItemsCount - 1).coerceAtLeast(0))
        preso = true
    }

    private fun colar() {
        // O último de agora pode ainda não estar medido: um número além dele vale o fim.
        lista.requestScrollToItem(Int.MAX_VALUE / 2)
    }

    @Composable
    fun Acompanhar(blocos: List<Bloco>, antes: Boolean) {
        LaunchedEffect(this) {
            snapshotFlow { lista.isScrollInProgress to lista.canScrollForward }.collect { (rolando, temMais) -> if (!temMais) preso = true else if (rolando) preso = false }
        }
        LaunchedEffect(this) {
            // O teclado que abre e a caixa que cresce tomam o lugar de baixo.
            snapshotFlow { lista.layoutInfo.viewportSize.height }.collect { if (preso) colar() }
        }
        val agora = blocos.firstOrNull()?.chave
        SideEffect {
            Snapshot.withoutReadObservation {
                if (preso) {
                    colar()
                } else if (primeiro != agora) {
                    val ancora = lista.layoutInfo.visibleItemsInfo.firstOrNull { it.key != ANTES }
                    val lugar = blocos.indexOfFirst { it.chave == ancora?.key }
                    if (ancora != null && lugar >= 0) lista.requestScrollToItem(lugar + if (antes) 1 else 0, -ancora.offset)
                }
                primeiro = agora
            }
        }
    }
}

/** Avisa o computador que a pessoa viu a resposta: com a tela na frente e o fim dela à vista. */
@Composable
private fun Lido(chat: String?, conversa: Conversa?, lista: LazyListState, ligacao: Ligacao) {
    var naFrente by remember { mutableStateOf(false) }
    LifecycleResumeEffect(Unit) {
        naFrente = true
        onPauseOrDispose { naFrente = false }
    }
    val chegou = conversa != null && !conversa.guardada && conversa.cabeca?.roda == false
    val ultimo = conversa?.blocos?.lastOrNull()?.chave
    LaunchedEffect(chat, naFrente, chegou, ultimo) {
        if (chat == null || !naFrente || !chegou) return@LaunchedEffect
        snapshotFlow { lista.canScrollForward }.collect { temMais -> if (!temMais) ligacao.lido(chat) }
    }
}

// ---------- embaixo da última mensagem ----------

/** O que a conversa faz agora ou, parada, por que parou e o botão que segue. */
@Composable
private fun LinhaDoAndamento(andamento: Andamento, relogio: Long, fazer: (String) -> Unit) {
    val cores = LocalCores.current
    Row(Modifier.fillMaxWidth().padding(top = 12.dp).heightIn(min = 28.dp), Arrangement.spacedBy(9.dp), Alignment.CenterVertically) {
        if (andamento.tipo == Andamento.Tipo.Roda) {
            Ponto(cores.destaque, respira = true)
            Escrito(andamento.texto?.ifEmpty { null } ?: stringResource(R.string.tom_roda), Letra.menor, Modifier.weight(1f), cor = cores.tenue, linhas = 1)
            return@Row
        }
        val texto = when (andamento.tipo) {
            Andamento.Tipo.Agendada -> stringResource(R.string.volta_as, hora(andamento.quando, relogio))
            Andamento.Tipo.Falhou -> stringResource(R.string.falhou)
            Andamento.Tipo.Parou -> stringResource(R.string.interrompida)
            else -> andamento.texto.orEmpty()
        }
        Escrito(texto, Letra.menor, Modifier.weight(1f), cor = cores.tenue)
        val (rotulo, acao) = when (andamento.tipo) {
            Andamento.Tipo.Falhou -> R.string.tentar_de_novo to "tentar"
            Andamento.Tipo.Agendada -> R.string.agora_mesmo to "retomar"
            Andamento.Tipo.Parou -> R.string.continuar to "continuar"
            else -> R.string.continuar to "retomar"
        }
        Botao(stringResource(rotulo)) { fazer(acao) }
    }
}

/** Uma mensagem que espera a vez no computador: vai agora ou sai da fila. */
@Composable
private fun LinhaDaFila(naFila: NaFila, fazer: (String, Array<out Pair<String, Any?>>) -> Unit) {
    val cores = LocalCores.current
    val campos = arrayOf<Pair<String, Any?>>("i" to naFila.i, "texto" to naFila.texto)
    Row(Modifier.fillMaxWidth().padding(top = 8.dp).clip(CantoDaPeca).background(cores.caixa).padding(start = 14.dp), verticalAlignment = Alignment.CenterVertically) {
        Icone(R.drawable.ic_clock, tamanho = 15.dp, cor = cores.apagado)
        Escrito(naFila.texto.ifEmpty { stringResource(R.string.so_anexos) }, Letra.menor, Modifier.weight(1f).padding(horizontal = 10.dp), cor = cores.tenue, linhas = 1)
        BotaoIcone(R.drawable.ic_arrow_up, stringResource(R.string.mandar_agora), tamanho = 17.dp) { fazer("da_fila_agora", campos) }
        BotaoIcone(R.drawable.ic_x, stringResource(R.string.tirar_da_fila), tamanho = 17.dp) { fazer("tirar_da_fila", campos) }
    }
}

/** Uma mensagem que ainda está neste celular. */
@Composable
private fun BalaoPorMandar(mensagem: PorMandar, rede: Rede, ligacao: Ligacao) {
    val cores = LocalCores.current
    Column(Modifier.fillMaxWidth().padding(top = 18.dp), horizontalAlignment = Alignment.End) {
        if (mensagem.anexos.isNotEmpty()) {
            Row(Modifier.padding(bottom = 6.dp), Arrangement.spacedBy(6.dp)) {
                mensagem.anexos.take(4).forEach { anexo ->
                    if (anexo.imagem) FotoDaqui(anexo.arquivo, Modifier.size(64.dp).clip(CantoDaPeca)) else ChipDoAnexo(anexo.nome)
                }
            }
        }
        if (mensagem.texto.isNotEmpty()) {
            Box(Modifier.widthIn(max = 560.dp).padding(start = 36.dp).clip(CantoDoCartao).background(cores.selecao.copy(alpha = 0.6f)).padding(horizontal = 14.dp, vertical = 10.dp)) {
                Escrito(mensagem.texto, Letra.corpo, cor = cores.balao.copy(alpha = 0.75f), linhas = 12)
            }
        }
        if (mensagem.erro == null) {
            Escrito(stringResource(if (rede == Rede.Ligada) R.string.enviando else R.string.esperando_conexao), Letra.meta, Modifier.padding(top = 5.dp, end = 4.dp), cor = cores.apagado)
        } else {
            Escrito(mensagem.erro, Letra.meta, Modifier.padding(top = 6.dp, end = 4.dp), cor = cores.vermelho)
        }
        if (mensagem.erro != null || rede != Rede.Ligada) {
            Row {
                Acao(stringResource(R.string.apagar)) { ligacao.desistir(mensagem.n) }
                if (mensagem.erro != null) Acao(stringResource(R.string.tentar_de_novo)) { ligacao.mandarDeNovo(mensagem.n) }
            }
        }
    }
}

/** O recuo que põe o texto de uma `Acao` no prumo do que está em cima dela. */
val NoPrumo = Modifier.offset(x = (-12).dp)

/** Uma ação em texto, pequena, com o alvo de um dedo. */
@Composable
fun Acao(texto: String, cor: Color = LocalCores.current.espera, modifier: Modifier = Modifier, aoTocar: () -> Unit) =
    Escrito(texto, Letra.rotulo, modifier.clip(Redondo).clickable(role = Role.Button, onClick = aoTocar).padding(horizontal = 12.dp, vertical = 13.dp), cor = cor, linhas = 1)
