package com.victormenegate.vitral.tela

import android.content.Context
import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import com.victormenegate.vitral.R
import java.text.DateFormat
import java.util.Date
import java.util.Locale
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.delay

/** Um campo de texto sem moldura: quem o usa dá o fundo. */
@Composable
fun Campo(
    texto: String,
    aoMudar: (String) -> Unit,
    dica: String,
    modifier: Modifier = Modifier,
    linhas: Int = 1,
    estilo: TextStyle = Letra.corpo,
    foco: FocusRequester? = null,
    acao: ImeAction = ImeAction.Default,
    aoAcao: () -> Unit = {},
) {
    val cores = LocalCores.current
    BasicTextField(
        texto,
        aoMudar,
        modifier.then(if (foco != null) Modifier.focusRequester(foco) else Modifier),
        textStyle = estilo.copy(color = cores.texto),
        cursorBrush = SolidColor(cores.destaque),
        singleLine = linhas == 1,
        maxLines = linhas,
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences, imeAction = acao),
        keyboardActions = KeyboardActions { aoAcao() },
        decorationBox = { dentro ->
            Box(contentAlignment = Alignment.CenterStart) {
                if (texto.isEmpty()) Escrito(dica, estilo, cor = cores.apagado, linhas = 1)
                dentro()
            }
        },
    )
}

/** O mesmo campo numa caixa escura, para as folhas e os cartões. */
@Composable
fun CampoNaCaixa(texto: String, aoMudar: (String) -> Unit, dica: String, modifier: Modifier = Modifier, linhas: Int = 1) =
    Box(modifier.fillMaxWidth().clip(CantoDaPeca).background(LocalCores.current.caixa).heightIn(min = 46.dp).padding(horizontal = 14.dp, vertical = 12.dp), Alignment.CenterStart) {
        Campo(texto, aoMudar, dica, Modifier.fillMaxWidth(), linhas)
    }

/** Pede um nome, com o de agora já escolhido inteiro. */
@Composable
fun PedirNome(titulo: String, agora: String, aoConfirmar: (String) -> Unit, aoFechar: () -> Unit) {
    val cores = LocalCores.current
    var nome by remember { mutableStateOf(TextFieldValue(agora, TextRange(0, agora.length))) }
    val foco = remember { FocusRequester() }
    fun ir() {
        val novo = nome.text.trim()
        if (novo.isEmpty() || novo == agora) aoFechar() else aoConfirmar(novo)
    }
    Dialogo(titulo, null, stringResource(R.string.salvar), ::ir, aoFechar) {
        LaunchedEffect(Unit) { foco.requestFocus() }
        BasicTextField(
            nome,
            { nome = it },
            Modifier.fillMaxWidth().clip(CantoDaPeca).background(cores.caixa).padding(14.dp).focusRequester(foco),
            textStyle = Letra.corpo.copy(color = cores.texto),
            cursorBrush = SolidColor(cores.destaque),
            singleLine = true,
            keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions { ir() },
        )
    }
}

fun avisar(contexto: Context, texto: String) = Toast.makeText(contexto, texto, Toast.LENGTH_LONG).show()

/** A hora de agora no relógio do computador, em segundos, atualizada a cada `passo`. */
@Composable
fun agora(relogio: Long, passo: Int = 20): Long {
    var hora by remember(relogio) { mutableLongStateOf(System.currentTimeMillis() / 1000 + relogio) }
    LaunchedEffect(relogio, passo) {
        while (true) {
            hora = System.currentTimeMillis() / 1000 + relogio
            delay(passo.seconds)
        }
    }
    return hora
}

/** "agora", "22 min", "3 h", "5 d", como na lista do computador; depois de um mês, a data. */
@Composable
fun quanto(quando: Long, agora: Long): String = when (val passou = agora - quando) {
    in Long.MIN_VALUE until 60 -> stringResource(R.string.agora)
    in 60 until 3600 -> "${passou / 60}\u202Fmin"
    in 3600 until 86_400 -> "${passou / 3600}\u202Fh"
    in 86_400 until 30 * 86_400 -> "${passou / 86_400}\u202Fd"
    else -> remember(quando) { DateFormat.getDateInstance(DateFormat.SHORT, Locale.getDefault()).format(Date(quando * 1000)) }
}

/** A hora do relógio, para embaixo de uma mensagem. */
@Composable
fun hora(quando: Long, relogio: Long): String = remember(quando, relogio) { DateFormat.getTimeInstance(DateFormat.SHORT, Locale.getDefault()).format(Date((quando - relogio) * 1000)) }

/** Quanto tempo a resposta já leva, como na caixa do computador: "00:19", "02:13", "1:05:07". */
fun cronometro(segundos: Long): String {
    val s = segundos.coerceAtLeast(0)
    val fim = "%02d:%02d".format(s / 60 % 60, s % 60)
    return if (s < 3600) fim else "${s / 3600}:$fim"
}
