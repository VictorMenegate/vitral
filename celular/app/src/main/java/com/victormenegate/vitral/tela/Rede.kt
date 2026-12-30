package com.victormenegate.vitral.tela

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.victormenegate.vitral.BuildConfig
import com.victormenegate.vitral.R
import com.victormenegate.vitral.ligacao.Ligacao
import com.victormenegate.vitral.ligacao.Rede
import com.victormenegate.vitral.ligacao.Vista
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.delay

/** O estado da conexão num título e, quando há o que fazer, numa explicação. */
private fun Rede.textos(): Pair<Int, Int?> = when (this) {
    Rede.Conectando, Rede.Ligada -> R.string.conectando to null
    Rede.NaoAchei -> R.string.rede_nao_achei to R.string.rede_nao_achei_texto
    Rede.SemInternet -> R.string.rede_sem_internet to null
    Rede.Fechado -> R.string.rede_fechado to R.string.rede_fechado_texto
}

@Composable
fun Rede.titulo(): String = stringResource(if (this == Rede.Ligada) R.string.rede_ligada else textos().first)

@Composable
fun Rede.cor(): Color = when (this) {
    Rede.Ligada -> LocalCores.current.verde
    Rede.Conectando -> LocalCores.current.espera
    else -> LocalCores.current.apagado
}

/**
 * A faixa que diz por que nada se mexe. Conectar leva um instante quase sempre: só o que demora
 * aparece. `curta`: na conversa, uma linha só.
 */
@Composable
fun FaixaDaRede(rede: Rede, aoTentar: () -> Unit, modifier: Modifier = Modifier, curta: Boolean = false) {
    val cores = LocalCores.current
    var mostra by remember { mutableStateOf(rede != Rede.Ligada && rede != Rede.Conectando) }
    // A que some continua com o texto dela até sumir.
    var qual by remember { mutableStateOf(rede) }
    LaunchedEffect(rede) {
        if (rede == Rede.Conectando && !mostra) delay(1200.milliseconds)
        if (rede != Rede.Ligada) qual = rede
        mostra = rede != Rede.Ligada
    }
    AnimatedVisibility(mostra, modifier, enter = fadeIn() + expandVertically(), exit = fadeOut() + shrinkVertically()) {
        val (titulo, texto) = qual.textos()
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp).clip(CantoDaPeca).background(cores.caixa).heightIn(min = 44.dp)
                .semantics { liveRegion = LiveRegionMode.Polite }.padding(start = 14.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
            Arrangement.spacedBy(10.dp),
            Alignment.CenterVertically,
        ) {
            if (qual == Rede.Conectando) Rodando(14.dp) else Icone(R.drawable.ic_unplug, tamanho = 18.dp, cor = cores.tenue)
            Column(Modifier.weight(1f).padding(vertical = 6.dp)) {
                Escrito(stringResource(titulo), Letra.rotulo, linhas = 1)
                if (texto != null && !curta) Escrito(stringResource(texto), Letra.meta, cor = cores.tenue)
            }
            if (qual != Rede.Conectando) Escrito(stringResource(R.string.tentar), Letra.rotulo, Modifier.clip(Redondo).clickable(onClick = aoTentar).padding(horizontal = 14.dp, vertical = 12.dp), cor = cores.espera, linhas = 1)
        }
    }
}

// ---------- a versão nova do app ----------

private fun partes(versao: String) = versao.substringBefore('-').split('.').map { it.toIntOrNull() ?: 0 }

/** A primeira versão vem depois da segunda? */
fun maisNova(uma: String, outra: String): Boolean {
    val a = partes(uma)
    val b = partes(outra)
    for (i in 0 until maxOf(a.size, b.size)) {
        val diferenca = a.getOrElse(i) { 0 } - b.getOrElse(i) { 0 }
        if (diferenca != 0) return diferenca > 0
    }
    return false
}

/** Como uma versão nossa se escreve. A do computador vai no endereço do que se baixa: nada além de números. */
private val VERSAO = Regex("""\d{1,4}(\.\d{1,4}){1,3}""")

/** A versão do Vitral do computador, quando a deste app ficou para trás. */
fun versaoNova(vista: Vista): String? = vista.pc?.versao?.takeIf { VERSAO.matches(it) && maisNova(it, BuildConfig.VERSION_NAME) }

fun enderecoDoApp(versao: String) = "https://github.com/VictorMenegate/vitral/releases/download/v$versao/vitral-android.apk"

/** O computador já tem uma versão que este app não tem: baixar, ou não falar mais dela. */
@Composable
fun FaixaDaVersao(vista: Vista, ligacao: Ligacao, modifier: Modifier = Modifier) {
    val cores = LocalCores.current
    val navegador = LocalUriHandler.current
    val versao = versaoNova(vista)?.takeIf { it != vista.dispensada } ?: return
    Row(
        modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp).clip(CantoDaPeca).background(cores.caixa).padding(start = 14.dp),
        Arrangement.spacedBy(10.dp),
        Alignment.CenterVertically,
    ) {
        Icone(R.drawable.ic_download, tamanho = 18.dp)
        Escrito(stringResource(R.string.versao_nova, versao), Letra.rotulo, Modifier.weight(1f), linhas = 1)
        Escrito(stringResource(R.string.baixar), Letra.rotulo, Modifier.clip(Redondo).clickable { navegador.openUri(enderecoDoApp(versao)) }.padding(horizontal = 10.dp, vertical = 14.dp), cor = cores.espera, linhas = 1)
        BotaoIcone(R.drawable.ic_x, stringResource(R.string.dispensar), tamanho = 16.dp) { ligacao.dispensar(versao) }
    }
}
