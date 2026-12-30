package com.victormenegate.vitral.aviso

import com.victormenegate.vitral.dados.Linha
import com.victormenegate.vitral.dados.Tom

/** O que uma conversa tem para avisar. Outra marca é outro aviso; a mesma, o mesmo. */
fun marca(linha: Linha): String? = when (linha.tom) {
    Tom.Nova -> "nova:${linha.quando}"
    Tom.Pedido -> "pedido:${linha.pedido?.id ?: linha.quando}"
    Tom.Parada -> "parada:${linha.quando}"
    Tom.Erro -> "erro:${linha.quando}"
    Tom.Roda, null -> null
}

/**
 * Da lista de agora, o que ainda não foi avisado, o que ficou resolvido (a notificação sai) e a marca
 * de cada uma para a próxima vez.
 */
class Novidades(linhas: List<Linha>, avisados: Map<String, String>) {
    val marcas: Map<String, String> = linhas.mapNotNull { l -> marca(l)?.let { l.id to it } }.toMap()
    val novas: List<Linha> = linhas.filter { l -> marcas[l.id]?.let { it != avisados[l.id] } == true }
    val resolvidas: Set<String> = avisados.keys - marcas.keys
}
