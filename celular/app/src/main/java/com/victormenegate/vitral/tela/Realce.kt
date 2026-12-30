package com.victormenegate.vitral.tela

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle

/** As cores do código, as mesmas do computador (`src/tema.rs`). */
private val DaPalavra = SpanStyle(Color(0xFFB39DFF))
private val DoTexto = SpanStyle(Color(0xFF8FE3A8))
private val DaFuncao = SpanStyle(Color(0xFF8FC0FF))
private val DoTipo = SpanStyle(Color(0xFF8FD3F5))
private val DoNumero = SpanStyle(Color(0xFFF5B642))
private val DoComentario = SpanStyle(Color(0xFF8A97BF), fontStyle = FontStyle.Italic)

/** Acima disto, o código vai numa cor só: colorir travaria a rolagem. */
private const val MAIOR_CODIGO = 20_000

private val PALAVRAS = (
    "abstract and as assert async await break case catch class const continue crate declare def default defer del delete do done elif else end enum esac except " +
        "export extends extern fi final finally fn for foreach from fun func function global go goto if impl implements import in include inline instanceof " +
        "interface internal is lambda let local loop match mod module move mut namespace new not object of open or override package pass private protected pub " +
        "public raise readonly ref return select static struct super suspend switch then throw throws trait try type typeof union unless unsafe until use using " +
        "val var virtual void when where while with yield"
    ).split(' ').toSet()
private val PALAVRAS_DO_SQL = (
    "add all alter and as asc between by case create delete desc distinct drop else end exists from full group having in index inner insert into is join " +
        "key left like limit not null offset on or order outer primary references returning right select set table then union unique update values view when where with"
    ).split(' ').toSet()
private val VALORES = setOf("true", "false", "null", "nil", "undefined", "None", "True", "False", "NULL")

/** As linguagens em que o jogo da velha começa um comentário. */
private val COM_JOGO = setOf("python", "py", "bash", "sh", "shell", "zsh", "fish", "console", "yaml", "yml", "toml", "ruby", "rb", "perl", "r", "dockerfile", "docker", "makefile", "make", "ini", "conf", "env", "elixir", "nix", "powershell", "ps1", "graphql")
private val COM_TRACOS = setOf("sql", "postgres", "postgresql", "mysql", "sqlite", "lua", "haskell", "hs")
private val SEM_COR = setOf("", "text", "txt", "plaintext", "markdown", "md")

private const val TEXTOS = """"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|`(?:\\.|[^`\\])*`"""
private fun pedacos(comentario: String) = Regex("($comentario)|($TEXTOS)|(\\b\\d[\\w.]*)|([A-Za-z_$][\\w$]*)(?=(\\s*\\()?)")
private val DE_BARRAS = pedacos("""//[^\n]*|/\*[\s\S]*?\*/|<!--[\s\S]*?-->""")
private val DE_JOGO = pedacos("""(?<![\w$])#[^\n]*""")
private val DE_TRACOS = pedacos("""--[^\n]*|/\*[\s\S]*?\*/""")

/** O código com as cores dele. Não entende a linguagem: acha as palavras dela, os textos, os números
 * e os comentários, que é o que faz um trecho ficar fácil de ler. */
fun realce(codigo: String, lingua: String, cores: Cores): AnnotatedString {
    val nome = lingua.lowercase()
    if (nome == "diff" || nome == "patch") return doDiff(codigo, cores)
    if (nome in SEM_COR || codigo.length > MAIOR_CODIGO) return AnnotatedString(codigo)
    val sql = nome in COM_TRACOS && nome != "lua"
    val palavras = if (sql) PALAVRAS_DO_SQL else PALAVRAS
    val regra = if (nome in COM_JOGO) DE_JOGO else if (nome in COM_TRACOS) DE_TRACOS else DE_BARRAS
    return buildAnnotatedString {
        append(codigo)
        for (achado in regra.findAll(codigo)) {
            val palavra = achado.groups[4]?.value
            val estilo = when {
                achado.groups[1] != null -> DoComentario
                achado.groups[2] != null -> DoTexto
                achado.groups[3] != null -> DoNumero
                palavra == null -> null
                palavra in VALORES -> DoNumero
                palavra in palavras || sql && palavra.lowercase() in palavras -> DaPalavra
                achado.groups[5] != null -> DaFuncao
                palavra.length > 1 && palavra[0].isUpperCase() -> DoTipo
                else -> null
            }
            if (estilo != null) addStyle(estilo, achado.range.first, achado.range.last + 1)
        }
    }
}
