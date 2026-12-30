package com.victormenegate.vitral.tela

import android.os.SystemClock
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import com.victormenegate.vitral.R
import com.victormenegate.vitral.dados.Pedido
import com.victormenegate.vitral.dados.Questao
import com.victormenegate.vitral.ligacao.Ligacao
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray

/** Quanto um pedido fica na tela antes de o toque nele valer, e quanto se segura o perigoso (ms). */
private const val ANTES_DE_VALER = 500L
private const val SEGURAR = 700

/** O que espera você, em cima da caixa. Com vários, um de cada vez. */
@Composable
fun CartaoDoPedido(pedido: Pedido, quantos: Int, chat: String, ligacao: Ligacao) {
    val contexto = LocalContext.current
    val escopo = rememberCoroutineScope()
    // Outro pedido é outro cartão: nada do que foi escrito num passa para o seguinte.
    key(pedido.id) {
        var indo by remember { mutableStateOf(false) }
        // O segundo toque de quem tocou duas vezes cairia no pedido que veio depois, sem ele ser lido.
        val apareceu = remember { SystemClock.uptimeMillis() }
        fun responder(acao: String, vararg campos: Pair<String, Any?>) {
            if (indo || SystemClock.uptimeMillis() - apareceu < ANTES_DE_VALER) return
            indo = true
            escopo.launch {
                ligacao.fazer(chat, acao, "pedido" to pedido.id, *campos)?.let { avisar(contexto, it) }
                indo = false
            }
        }
        ConteudoDoPedido(pedido, quantos, indo, ::responder)
    }
}

@Composable
fun ConteudoDoPedido(pedido: Pedido, quantos: Int, indo: Boolean, responder: (String, Array<out Pair<String, Any?>>) -> Unit) {
    val cores = LocalCores.current
    val teto = (LocalConfiguration.current.screenHeightDp * 0.62f).dp
    Column(
        Modifier.fillMaxWidth().heightIn(max = teto).clip(CantoDoCartao).background(cores.cartao).border(1.dp, if (pedido.perigoso) cores.vermelho.copy(alpha = 0.45f) else cores.espera.copy(alpha = 0.35f), CantoDoCartao).padding(14.dp),
        Arrangement.spacedBy(10.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(9.dp), verticalAlignment = Alignment.CenterVertically) {
            val desenho = when (pedido.tipo) {
                Pedido.Tipo.Pergunta -> R.drawable.ic_circle_question_mark
                Pedido.Tipo.Plano -> R.drawable.ic_list_checks
                Pedido.Tipo.Permissao -> if (pedido.perigoso) R.drawable.ic_triangle_alert else R.drawable.ic_shield_question_mark
            }
            Icone(desenho, tamanho = 18.dp, cor = if (pedido.perigoso) cores.vermelho else cores.espera)
            Escrito(pedido.titulo, Letra.titulo, Modifier.weight(1f), linhas = 3)
            if (quantos > 1) Escrito(stringResource(R.string.um_de, quantos), Letra.meta, cor = cores.apagado, linhas = 1)
        }
        when (pedido.tipo) {
            Pedido.Tipo.Permissao -> Permissao(pedido, indo, responder)
            Pedido.Tipo.Plano -> Plano(pedido, indo, responder)
            Pedido.Tipo.Pergunta -> Pergunta(pedido, indo, responder)
        }
    }
}

@Composable
private fun androidx.compose.foundation.layout.ColumnScope.Permissao(pedido: Pedido, indo: Boolean, responder: (String, Array<out Pair<String, Any?>>) -> Unit) {
    val cores = LocalCores.current
    Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
        pedido.motivo?.takeIf { it.isNotBlank() }?.let { Escrito(it, Letra.menor, cor = cores.tenue) }
        if (pedido.fora) Escrito(stringResource(R.string.fora_da_pasta), Letra.menor, cor = cores.ambar)
        pedido.aviso?.let { Escrito(it, Letra.menor, cor = cores.ambar) }
        pedido.comando?.let { comando ->
            Box(Modifier.fillMaxWidth().clip(CantoDaPeca).background(cores.fundo).padding(12.dp)) {
                SelectionContainer { Text(comVermelhos(comando, pedido.vermelhos, cores), color = cores.texto, style = Letra.codigo) }
            }
        }
        if (pedido.linhas.isNotEmpty()) {
            Box(Modifier.fillMaxWidth().clip(CantoDaPeca).background(cores.fundo).padding(12.dp)) {
                SelectionContainer { Text(remember(pedido.linhas, cores) { linhas(pedido.linhas, cores) }, style = Letra.codigo) }
            }
        }
    }
    if (pedido.sempre != null) {
        Botao(stringResource(R.string.permitir_sempre, pedido.sempre), Modifier.fillMaxWidth(), fundo = cores.caixa, ligado = !indo) { responder("permitir", arrayOf("sempre" to true)) }
    }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Botao(pedido.negar, Modifier.weight(1f), ligado = !indo) { responder("negar", emptyArray()) }
        if (pedido.perigoso) {
            BotaoDeSegurar(pedido.permitir, Modifier.weight(1f), !indo) { responder("permitir", emptyArray()) }
        } else {
            BotaoPrincipal(pedido.permitir, Modifier.weight(1f), ligado = !indo) { responder("permitir", emptyArray()) }
        }
    }
    if (pedido.perigoso) Escrito(stringResource(R.string.segure), Letra.meta, Modifier.align(Alignment.End), cor = cores.apagado)
}

/** Um texto com alguns trechos em vermelho: o que pode estragar algo, ou o que falhou. */
fun comVermelhos(texto: String, trechos: List<IntRange>, cores: Cores): AnnotatedString = buildAnnotatedString {
    append(texto)
    trechos.forEach { trecho -> if (trecho.last < texto.length) addStyle(SpanStyle(cores.vermelho), trecho.first, trecho.last + 1) }
}

private fun linhas(linhas: List<Pair<String, String>>, cores: Cores): AnnotatedString = buildAnnotatedString {
    linhas.forEachIndexed { i, (sinal, texto) ->
        if (i > 0) append('\n')
        val cor = when (sinal) {
            "+" -> cores.verde
            "-" -> cores.vermelho
            "~" -> cores.apagado
            else -> cores.tenue
        }
        withStyle(SpanStyle(cor)) { append(if (sinal == "~") texto else "$sinal $texto") }
    }
}

/** O que pode estragar algo só se permite segurando: o botão enche enquanto o dedo está nele. */
@Composable
private fun BotaoDeSegurar(texto: String, modifier: Modifier, ligado: Boolean, aoSegurar: () -> Unit) {
    val cores = LocalCores.current
    val tato = LocalHapticFeedback.current
    val escopo = rememberCoroutineScope()
    val cheio = remember { Animatable(0f) }
    val acao by rememberUpdatedState(aoSegurar)
    Box(
        modifier.heightIn(min = 44.dp).clip(Redondo).background(cores.vermelho.copy(alpha = 0.22f))
            .drawBehind { drawRect(cores.vermelho.copy(alpha = 0.55f), size = Size(size.width * cheio.value, size.height)) }
            .semantics {
                role = Role.Button
                // Quem usa leitor de tela já ouviu o comando e o aviso: o toque duplo vale.
                onClick {
                    acao()
                    true
                }
            }
            .pointerInput(ligado) {
                if (!ligado) return@pointerInput
                awaitEachGesture {
                    awaitFirstDown()
                    val enchendo = escopo.launch {
                        // Quem conta é o relógio: com as animações do Android desligadas, a de encher
                        // acaba no primeiro quadro.
                        launch { cheio.animateTo(1f, tween(SEGURAR, easing = LinearEasing)) }
                        delay(SEGURAR.toLong())
                        tato.performHapticFeedback(HapticFeedbackType.LongPress)
                        acao()
                    }
                    waitForUpOrCancellation()
                    enchendo.cancel()
                    escopo.launch { cheio.animateTo(0f, tween(160)) }
                }
            }.padding(horizontal = 18.dp, vertical = 10.dp),
        Alignment.Center,
    ) { Escrito(texto, Letra.rotulo, linhas = 1) }
}

@Composable
private fun androidx.compose.foundation.layout.ColumnScope.Plano(pedido: Pedido, indo: Boolean, responder: (String, Array<out Pair<String, Any?>>) -> Unit) {
    val cores = LocalCores.current
    var recusando by rememberSaveable { mutableStateOf(false) }
    var mudancas by rememberSaveable { mutableStateOf("") }
    Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
        SelectionContainer { Formatado(pedido.texto, estilo = Letra.menor) }
    }
    if (recusando) {
        CampoNaCaixa(mudancas, { mudancas = it }, stringResource(R.string.o_que_mudar), linhas = 4)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Botao(stringResource(R.string.cancelar), Modifier.weight(1f)) { recusando = false }
            BotaoPrincipal(stringResource(R.string.recusar), Modifier.weight(1f), ligado = !indo) { responder("negar", arrayOf("texto" to mudancas.trim().ifEmpty { null })) }
        }
    } else {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Botao(stringResource(R.string.recusar), Modifier.weight(1f), ligado = !indo) { recusando = true }
            BotaoPrincipal(stringResource(R.string.aprovar), Modifier.weight(1f), ligado = !indo) { responder("permitir", emptyArray()) }
        }
        pedido.depois?.let { Escrito(stringResource(R.string.segue_em, it), Letra.meta, Modifier.align(Alignment.End), cor = cores.apagado) }
    }
}

/** As escolhas de uma pergunta: o rótulo de cada marcada e o texto da "Outra". */
private class Respostas {
    val marcadas = mutableStateMapOf<Pair<Int, Int>, Boolean>()
    val outras = mutableStateMapOf<Int, String>()

    /** Como a janela do computador junta: os rótulos na ordem das opções e o texto escrito no fim. */
    fun de(i: Int, questao: Questao): String =
        (questao.opcoes.filterIndexed { o, _ -> marcadas[i to o] == true }.map { it.rotulo } + listOfNotNull(outras[i]?.trim()?.ifEmpty { null })).joinToString(", ")

    companion object {
        /** Sair da conversa e voltar não apaga o que já foi respondido. */
        val Guardadas = listSaver<Respostas, Any>(
            save = { r -> r.marcadas.filterValues { it }.keys.map { (i, o) -> intArrayOf(i, o) } + r.outras.map { (i, texto) -> arrayListOf(i.toString(), texto) } },
            restore = { salvo ->
                Respostas().apply {
                    salvo.forEach { if (it is IntArray) marcadas[it[0] to it[1]] = true else if (it is List<*>) outras[it[0].toString().toInt()] = it[1].toString() }
                }
            },
        )
    }
}

@Composable
private fun androidx.compose.foundation.layout.ColumnScope.Pergunta(pedido: Pedido, indo: Boolean, responder: (String, Array<out Pair<String, Any?>>) -> Unit) {
    val respostas = rememberSaveable(saver = Respostas.Guardadas) { Respostas() }
    Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()), Arrangement.spacedBy(18.dp)) {
        pedido.questoes.forEachIndexed { i, questao -> UmaQuestao(i, questao, respostas) }
    }
    val prontas = pedido.questoes.mapIndexed { i, q -> q.texto to respostas.de(i, q) }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        // Sem resposta nenhuma, o agente segue sabendo que a pergunta foi dispensada.
        Botao(stringResource(R.string.pular), Modifier.weight(1f), ligado = !indo) { responder("pergunta", arrayOf("respostas" to JSONArray())) }
        BotaoPrincipal(stringResource(R.string.responder), Modifier.weight(1f), ligado = !indo && prontas.all { it.second.isNotEmpty() }) {
            responder("pergunta", arrayOf("respostas" to JSONArray(prontas.map { (pergunta, resposta) -> JSONArray(listOf(pergunta, resposta)) })))
        }
    }
}

@Composable
private fun UmaQuestao(i: Int, questao: Questao, respostas: Respostas) = Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
    val cores = LocalCores.current
    if (questao.cabecalho.isNotBlank()) Escrito(questao.cabecalho, Letra.secao, cor = cores.espera, linhas = 1)
    Escrito(questao.texto, Letra.corpo, Modifier.padding(bottom = 2.dp))
    questao.opcoes.forEachIndexed { o, opcao ->
        val marcada = respostas.marcadas[i to o] == true
        val toque = if (questao.varias) {
            Modifier.toggleable(marcada, role = Role.Checkbox) { respostas.marcadas[i to o] = it }
        } else {
            Modifier.selectable(marcada, role = Role.RadioButton) {
                questao.opcoes.indices.forEach { respostas.marcadas[i to it] = it == o }
                respostas.outras.remove(i)
            }
        }
        Row(
            Modifier.fillMaxWidth().clip(CantoDaPeca).background(if (marcada) cores.selecao else cores.caixa).then(toque).heightIn(min = 46.dp).padding(horizontal = 14.dp, vertical = 10.dp),
            Arrangement.spacedBy(12.dp),
            Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Escrito(opcao.rotulo, Letra.rotulo)
                if (opcao.descricao.isNotBlank()) Escrito(opcao.descricao, Letra.meta, cor = cores.tenue)
            }
            Box(Modifier.size(18.dp)) { if (marcada) Icone(R.drawable.ic_check, tamanho = 18.dp, cor = cores.espera) }
        }
    }
    CampoNaCaixa(
        respostas.outras[i].orEmpty(),
        { escrito ->
            respostas.outras[i] = escrito
            // Numa pergunta de uma resposta só, escrever outra desmarca a que estava.
            if (!questao.varias && escrito.isNotBlank()) questao.opcoes.indices.forEach { respostas.marcadas[i to it] = false }
        },
        stringResource(R.string.outra),
        linhas = 4,
    )
}
