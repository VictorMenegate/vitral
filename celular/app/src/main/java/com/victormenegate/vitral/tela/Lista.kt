package com.victormenegate.vitral.tela

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.Text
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.victormenegate.vitral.R
import com.victormenegate.vitral.dados.Linha
import com.victormenegate.vitral.dados.Tom
import com.victormenegate.vitral.dados.objetos
import com.victormenegate.vitral.ligacao.Ligacao
import com.victormenegate.vitral.ligacao.Rede
import com.victormenegate.vitral.ligacao.Resposta
import com.victormenegate.vitral.ligacao.Vista
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject

/** O alto de uma tela: 56 de altura, por baixo da barra do sistema. */
@Composable
fun Topo(modifier: Modifier = Modifier, conteudo: @Composable RowScope.() -> Unit) =
    Row(modifier.fillMaxWidth().statusBarsPadding().heightIn(min = 56.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically, content = conteudo)

/** A cor de cada estado: as mesmas do contorno das abas e do ponto da lista do computador. */
@Composable
fun Tom.cor(): Color = with(LocalCores.current) {
    when (this@cor) {
        Tom.Nova -> verde
        Tom.Pedido, Tom.Parada -> espera
        Tom.Erro -> vermelho
        Tom.Roda -> destaque
    }
}

@Composable
private fun Tom.emPalavras(): String = stringResource(
    when (this) {
        Tom.Nova -> R.string.tom_nova
        Tom.Pedido, Tom.Parada -> R.string.tom_espera
        Tom.Erro -> R.string.tom_erro
        Tom.Roda -> R.string.tom_roda
    },
)

@Composable
fun Lista(vista: Vista, ligacao: Ligacao, abrir: (String) -> Unit, nova: () -> Unit, ajustes: () -> Unit) {
    val cores = LocalCores.current
    val agora = agora(vista.relogio)
    var buscando by rememberSaveable { mutableStateOf(false) }
    var segurada by remember { mutableStateOf<Linha?>(null) }
    val escopo = rememberCoroutineScope()
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize()) {
            if (buscando) {
                Busca(vista, ligacao, agora, abrir, { segurada = it }) { buscando = false }
            } else {
                Topo {
                    Row(Modifier.weight(1f).clip(Redondo).clickable(role = Role.Button, onClick = ajustes).padding(horizontal = 12.dp, vertical = 10.dp), Arrangement.spacedBy(9.dp), Alignment.CenterVertically) {
                        Ponto(vista.rede.cor(), respira = vista.rede == Rede.Conectando)
                        Escrito(vista.pc?.nome?.ifEmpty { null } ?: stringResource(R.string.computador), Letra.titulo, linhas = 1)
                    }
                    BotaoIcone(R.drawable.ic_search, stringResource(R.string.buscar)) { buscando = true }
                    BotaoIcone(R.drawable.ic_settings, stringResource(R.string.ajustes), aoTocar = ajustes)
                }
                FaixaDaRede(vista.rede, ligacao::tentar)
                FaixaDaVersao(vista, ligacao)
                Conversas(vista, agora, abrir) { segurada = it }
            }
        }
        if (!buscando && vista.comLista) {
            Box(
                Modifier.align(Alignment.BottomEnd).navigationBarsPadding().padding(20.dp).size(56.dp).clip(Redondo).background(cores.destaque).clickable(role = Role.Button, onClick = nova),
                Alignment.Center,
            ) { Icone(R.drawable.ic_plus, tamanho = 24.dp, cor = cores.sobreDestaque, descricao = stringResource(R.string.nova_conversa)) }
        }
    }
    segurada?.let { linha -> FolhaDaConversa(linha, ligacao, escopo) { segurada = null } }
}

@Composable
private fun Conversas(vista: Vista, agora: Long, abrir: (String) -> Unit, segurar: (Linha) -> Unit) {
    val cores = LocalCores.current
    if (vista.linhas.isEmpty()) {
        Box(Modifier.fillMaxSize().padding(32.dp), Alignment.Center) {
            when {
                vista.comLista -> Escrito(stringResource(R.string.lista_vazia), Letra.corpo, cor = cores.tenue, alinhado = TextAlign.Center)
                vista.rede.vem -> Rodando(22.dp)
            }
        }
        return
    }
    val secoes = remember(vista.linhas) { vista.linhas.groupBy(Linha::secao) }
    val pe = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    LazyColumn(Modifier.fillMaxSize(), rememberLazyListState(), PaddingValues(top = 4.dp, bottom = pe + 92.dp)) {
        secoes.forEach { (secao, linhas) ->
            item("s$secao", "secao") { Secao(vista.secoes.getOrNull(secao).orEmpty(), linhas.size, Modifier.animateItem()) }
            items(linhas, Linha::id, { "linha" }) { linha -> LinhaDaLista(linha, agora, Modifier.animateItem(), { segurar(linha) }) { abrir(linha.id) } }
        }
    }
}

@Composable
private fun Secao(nome: String, quantas: Int, modifier: Modifier) = Row(modifier.padding(start = 20.dp, top = 18.dp, bottom = 6.dp), Arrangement.spacedBy(6.dp)) {
    Escrito(nome, Letra.secao, cor = LocalCores.current.tenue)
    Escrito("$quantas", Letra.meta, cor = LocalCores.current.apagado)
}

/** Uma conversa: uma linha parada, duas trabalhando ou esperando você. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun LinhaDaLista(linha: Linha, agora: Long, modifier: Modifier = Modifier, aoSegurar: () -> Unit, aoTocar: () -> Unit) {
    val cores = LocalCores.current
    val tom = linha.tom
    val estado = tom?.emPalavras()
    Column(
        modifier.fillMaxWidth().padding(horizontal = 8.dp).clip(CantoDaPeca)
            .combinedClickable(onLongClickLabel = stringResource(R.string.mais_opcoes), onLongClick = aoSegurar, onClick = aoTocar)
            .semantics { if (estado != null) stateDescription = estado }
            .heightIn(min = 46.dp).padding(horizontal = 12.dp, vertical = 10.dp),
        Arrangement.spacedBy(2.dp, Alignment.CenterVertically),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(
                linha.titulo,
                Modifier.weight(1f),
                color = cores.texto,
                style = if (tom != null && tom != Tom.Roda) Letra.linha.copy(fontWeight = FontWeight.SemiBold) else Letra.linha,
                // Cortado seco, como na lista do computador.
                softWrap = false,
                maxLines = 1,
                overflow = TextOverflow.Clip,
            )
            if (tom != null) Ponto(tom.cor(), respira = tom == Tom.Roda)
            Escrito(quanto(linha.quando, agora), Letra.meta, cor = cores.apagado, linhas = 1)
        }
        val embaixo = listOfNotNull(linha.estado, linha.faz).filter { it.isNotBlank() }
        if (embaixo.isNotEmpty()) Escrito(embaixo.joinToString(" · "), Letra.meta, cor = if (tom == Tom.Roda) cores.tenue else tom?.cor() ?: cores.tenue, linhas = 1)
    }
}

// ---------- a busca ----------

@Composable
private fun Busca(vista: Vista, ligacao: Ligacao, agora: Long, abrir: (String) -> Unit, segurar: (Linha) -> Unit, aoFechar: () -> Unit) {
    val cores = LocalCores.current
    var texto by rememberSaveable { mutableStateOf("") }
    var arquivadas by rememberSaveable { mutableStateOf(false) }
    var achadas by remember { mutableStateOf<List<Linha>?>(null) }
    val foco = remember { FocusRequester() }
    BackHandler(onBack = aoFechar)
    LaunchedEffect(Unit) { if (texto.isEmpty()) foco.requestFocus() }
    LaunchedEffect(texto, arquivadas, vista.rede == Rede.Ligada) {
        if (texto.isBlank() && !arquivadas) {
            achadas = null
            return@LaunchedEffect
        }
        delay(250.milliseconds)
        val veio = ligacao.pedir(JSONObject().put("q", "busca").put("texto", texto).put("arquivadas", arquivadas))
        // Sem o computador, procura no que este celular já viu.
        achadas = if (veio is Resposta.Veio) veio.lista.objetos().map(Linha::de) else vista.linhas.filter { !arquivadas && it.titulo.contains(texto.trim(), ignoreCase = true) }
    }
    Topo {
        BotaoIcone(R.drawable.ic_arrow_left, stringResource(R.string.voltar), aoTocar = aoFechar)
        Campo(texto, { texto = it }, stringResource(R.string.buscar), Modifier.weight(1f).padding(end = 8.dp), foco = foco, acao = ImeAction.Search)
        if (texto.isNotEmpty()) BotaoIcone(R.drawable.ic_x, stringResource(R.string.limpar), tamanho = 18.dp) { texto = "" }
    }
    Row(Modifier.padding(horizontal = 16.dp, vertical = 4.dp), Arrangement.spacedBy(8.dp)) {
        Filtro(stringResource(R.string.conversas), !arquivadas) { arquivadas = false }
        Filtro(stringResource(R.string.arquivadas), arquivadas) { arquivadas = true }
    }
    val lista = achadas ?: return
    if (lista.isEmpty()) {
        Escrito(stringResource(R.string.nada_achado), Letra.corpo, Modifier.fillMaxWidth().padding(32.dp), cor = cores.tenue, alinhado = TextAlign.Center)
        return
    }
    val pe = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    LazyColumn(Modifier.fillMaxSize().imePadding(), contentPadding = PaddingValues(top = 6.dp, bottom = pe + 16.dp)) {
        items(lista, Linha::id) { linha -> LinhaDaLista(linha, agora, aoSegurar = { segurar(linha) }) { abrir(linha.id) } }
    }
}

@Composable
fun Filtro(texto: String, marcado: Boolean, aoTocar: () -> Unit) {
    val cores = LocalCores.current
    Box(
        Modifier.heightIn(min = 36.dp).clip(Redondo).background(if (marcado) cores.selecao else cores.caixa).selectable(marcado, role = Role.Tab, onClick = aoTocar).padding(horizontal = 14.dp, vertical = 8.dp),
        Alignment.Center,
    ) { Escrito(texto, Letra.rotulo, cor = if (marcado) cores.texto else cores.tenue, linhas = 1) }
}

// ---------- o que se faz com uma conversa ----------

/** O que dá para fazer com uma conversa inteira. `escopo`: o da tela de baixo, que fica depois que a
 * folha fecha. */
@Composable
fun FolhaDaConversa(linha: Linha, ligacao: Ligacao, escopo: CoroutineScope, aoFechar: () -> Unit) {
    val contexto = LocalContext.current
    var renomeando by remember { mutableStateOf(false) }
    fun fazer(acao: String, vararg campos: Pair<String, Any?>) {
        escopo.launch { ligacao.fazer(linha.id, acao, *campos)?.let { avisar(contexto, it) } }
        aoFechar()
    }
    if (renomeando) {
        PedirNome(stringResource(R.string.renomear), linha.titulo, { fazer("renomear", "titulo" to it) }, aoFechar)
        return
    }
    Folha(linha.titulo, aoFechar) {
        LinhaDaFolha(stringResource(R.string.renomear), icone = R.drawable.ic_pencil, aoTocar = { renomeando = true })
        if (!linha.arquivada) {
            LinhaDaFolha(stringResource(if (linha.fixada) R.string.soltar else R.string.fixar), icone = if (linha.fixada) R.drawable.ic_pin_off else R.drawable.ic_pin, aoTocar = { fazer("fixar") })
            if (linha.tom == null) LinhaDaFolha(stringResource(R.string.nao_lida), icone = R.drawable.ic_mail, aoTocar = { fazer("nao_lida") })
        }
        LinhaDaFolha(
            stringResource(if (linha.arquivada) R.string.desarquivar else R.string.arquivar),
            icone = if (linha.arquivada) R.drawable.ic_archive_restore else R.drawable.ic_archive,
            aoTocar = { fazer("arquivar") },
        )
    }
}
