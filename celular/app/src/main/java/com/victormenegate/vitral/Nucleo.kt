package com.victormenegate.vitral

import android.content.Context

/**
 * A ponte com o computador. As conexões e a ponta são números: um que já fechou só devolve falha.
 * Tudo o que espera a rede bloqueia quem chama, então nunca na tela.
 */
interface Ponte {
    /** Uma chave secreta nova, de 32 bytes: é ela que diz quem é este celular. */
    fun novaChave(): ByteArray

    /** O convite do QR code: `{"destino":…,"segredo":"…"}`, ou nada se o texto não é um. */
    fun lerConvite(texto: String): String?

    /** Abre a ponta deste celular; 0 se não deu. */
    fun abrir(chave: ByteArray): Long

    /**
     * Conecta ao computador. Positivo: a conexão. 0: não achei o computador. Negativo: ele recusou,
     * com o código trocado de sinal (`Fim`).
     */
    fun conectar(ponta: Long, destino: String, oi: String, prazoMs: Int): Long

    /** O que o computador disse ao aceitar: o nome, a versão e onde ele está agora. */
    fun pc(conexao: Long): String

    fun mandar(conexao: Long, json: ByteArray): Boolean

    /** O próximo quadro do computador; nulo quando a conexão acaba. */
    fun receber(conexao: Long): ByteArray?

    /** Um pedido com resposta própria. O primeiro byte dela: 0 é o conteúdo, 1 é o motivo. */
    fun pedir(conexao: Long, cabecalho: ByteArray, corpo: ByteArray): ByteArray?

    /** O computador ainda responde? Volta falso se a resposta não vem em `prazoMs`. */
    fun viva(conexao: Long, prazoMs: Int): Boolean

    /** O caminho de agora: positivo é direto, negativo é pelo relay; o tamanho é a ida e volta em ms, mais 1. */
    fun caminho(conexao: Long): Int

    /** Por que a conexão fechou (`Fim`); 0 se ela só caiu. */
    fun motivo(conexao: Long): Int

    fun fechar(conexao: Long)

    /** A rede do celular mudou (Wi-Fi, 4G): os caminhos são refeitos já. */
    fun redeMudou(ponta: Long)

    /** Fecha a ponta: sem ela o app não fala com ninguém. */
    fun desligar(ponta: Long)
}

/** A ponte de verdade, em Rust (`celular/nucleo`). */
object Nucleo : Ponte {
    init {
        System.loadLibrary("vitral_celular")
    }

    /** Antes de tudo, uma vez: o iroh lê o DNS e as redes do sistema por aqui. */
    external fun preparar(contexto: Context)

    external override fun novaChave(): ByteArray
    external override fun lerConvite(texto: String): String?
    external override fun abrir(chave: ByteArray): Long
    external override fun conectar(ponta: Long, destino: String, oi: String, prazoMs: Int): Long
    external override fun pc(conexao: Long): String
    external override fun mandar(conexao: Long, json: ByteArray): Boolean
    external override fun receber(conexao: Long): ByteArray?
    external override fun pedir(conexao: Long, cabecalho: ByteArray, corpo: ByteArray): ByteArray?
    external override fun viva(conexao: Long, prazoMs: Int): Boolean
    external override fun caminho(conexao: Long): Int
    external override fun motivo(conexao: Long): Int
    external override fun fechar(conexao: Long)
    external override fun redeMudou(ponta: Long)
    external override fun desligar(ponta: Long)
}

/** Por que o computador recusou ou fechou (`vitral_ponte::fim`). */
object Fim {
    const val NAO_AUTORIZADO = 1
    const val CONVITE_INVALIDO = 2
    const val REMOVIDO = 3
    const val DESLIGADO = 4
    const val PROTOCOLO = 5
    const val SUBSTITUIDA = 6
}
