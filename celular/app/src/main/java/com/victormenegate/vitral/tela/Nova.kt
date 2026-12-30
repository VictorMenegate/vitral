package com.victormenegate.vitral.tela

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.victormenegate.vitral.R
import com.victormenegate.vitral.dados.AgenteComModelos
import com.victormenegate.vitral.dados.Guarda
import com.victormenegate.vitral.dados.ParaNova
import com.victormenegate.vitral.ligacao.Ligacao
import com.victormenegate.vitral.ligacao.Rede
import com.victormenegate.vitral.ligacao.Resposta
import com.victormenegate.vitral.ligacao.Vista
import org.json.JSONObject

/** Os modelos de cada agente, com o nome dele em cima. */
@Composable
fun Modelos(agentes: List<AgenteComModelos>, aoEscolher: (String) -> Unit) = agentes.forEach { agente ->
    Row(Modifier.padding(start = 20.dp, top = 14.dp, bottom = 4.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        Marca(agente.agente)
        Escrito(agente.nome, Letra.secao, cor = LocalCores.current.tenue)
    }
    agente.modelos.forEach { modelo -> LinhaDaFolha(modelo.nome, modelo.descricao, marcada = modelo.marcada, aoTocar = { aoEscolher(modelo.valor) }) }
}

/** Uma conversa nova: a pasta, o modelo e a primeira mensagem. */
@Composable
fun Nova(vista: Vista, guarda: Guarda, ligacao: Ligacao, aoVoltar: () -> Unit, aoMandar: (String) -> Unit) {
    val cores = LocalCores.current
    val campo = rememberTextFieldState()
    val anexos = rememberAnexos()
    var dados by remember { mutableStateOf<ParaNova?>(null) }
    // Nulo: a de sempre (a da última vez, ou a primeira). Vazio: sem pasta.
    var pasta by rememberSaveable { mutableStateOf(guarda.pastaDaNova) }
    // Só o que se escolheu aqui vai com a mensagem: sem escolha, vale o padrão do computador.
    var modelo by rememberSaveable { mutableStateOf<String?>(null) }
    var folha by remember { mutableStateOf<Int?>(null) }
    LaunchedEffect(vista.rede == Rede.Ligada) {
        val veio = ligacao.pedir(JSONObject().put("q", "nova"))
        if (veio is Resposta.Veio) dados = ParaNova.de(veio.json)
    }
    val pastas = dados?.pastas.orEmpty()
    val escolhida = if (pasta == "") null else pastas.find { it.caminho == pasta } ?: pastas.firstOrNull()
    val agentes = dados?.agentes.orEmpty().map { a -> a.copy(modelos = a.modelos.map { if (modelo == null) it else it.copy(marcada = it.valor == modelo) }) }
    val escolhido = modelo?.let { m -> agentes.firstNotNullOfOrNull { a -> a.modelos.find { it.valor == m }?.let { a.agente to it } } }

    Column(Modifier.fillMaxSize().luzDeBaixo(cores.destaque)) {
        Topo {
            BotaoIcone(R.drawable.ic_arrow_left, stringResource(R.string.voltar), aoTocar = aoVoltar)
            Escrito(stringResource(R.string.nova_conversa), Letra.titulo, Modifier.weight(1f).padding(horizontal = 4.dp), linhas = 1)
        }
        FaixaDaRede(vista.rede, ligacao::tentar, curta = true)
        Spacer(Modifier.weight(1f))
        Column(Modifier.imePadding().navigationBarsPadding().padding(8.dp)) {
            Caixa(
                campo,
                anexos,
                guarda.anexos,
                dica = stringResource(R.string.mensagem),
                ligada = true,
                roda = false,
                aoParar = {},
                podeEsperar = false,
                aoMandar = {
                    guarda.pastaDaNova = if (pasta == "") "" else escolhida?.caminho
                    val n = ligacao.mandarMensagem("", campo.text.toString().trim(), anexos.value, pasta = escolhida?.caminho, modelo = escolhido?.second?.valor)
                    // Esta tela fica guardada como estava: a próxima conversa nova começa vazia.
                    campo.clearText()
                    anexos.value = emptyList()
                    aoMandar(n)
                },
                escrevendo = true,
            ) {
                dados?.let { padrao ->
                    Pilula(escolhida?.nome ?: stringResource(R.string.sem_pasta)) { folha = R.string.pasta }
                    Pilula(escolhido?.second?.nome ?: padrao.modelo, desenho = marcaDe(escolhido?.first ?: padrao.agente)) { folha = R.string.modelo }
                }
            }
        }
    }
    val qual = folha ?: return
    Folha(stringResource(qual), { folha = null }) {
        if (qual == R.string.modelo) {
            Modelos(agentes) {
                modelo = it
                folha = null
            }
        } else {
            pastas.forEach { p ->
                LinhaDaFolha(p.nome, p.onde, R.drawable.ic_folder, marcada = p == escolhida, aoTocar = {
                    pasta = p.caminho
                    folha = null
                })
            }
            LinhaDaFolha(stringResource(R.string.sem_pasta), marcada = escolhida == null, icone = R.drawable.ic_x, aoTocar = {
                pasta = ""
                folha = null
            })
        }
        if (dados == null) Box(Modifier.fillMaxWidth().padding(28.dp), Alignment.Center) { Rodando(20.dp) }
    }
}
