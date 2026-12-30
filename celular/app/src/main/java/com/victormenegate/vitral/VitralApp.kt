package com.victormenegate.vitral

import android.app.Application
import android.content.Context
import com.victormenegate.vitral.aviso.Avisos
import com.victormenegate.vitral.aviso.Servico
import com.victormenegate.vitral.dados.Avisar
import com.victormenegate.vitral.dados.Guarda
import com.victormenegate.vitral.dados.Linha
import com.victormenegate.vitral.dados.Tom
import com.victormenegate.vitral.ligacao.Ligacao
import com.victormenegate.vitral.tela.Imagens

class VitralApp : Application() {
    val guarda by lazy { Guarda(this, Nucleo::novaChave) }
    val avisos by lazy { Avisos(this, guarda) }
    val ligacao by lazy { Ligacao(this, guarda, Nucleo).also { it.aoMudarALista = ::listaMudou } }
    val imagens by lazy { Imagens(ligacao) }

    override fun onCreate() {
        super.onCreate()
        Nucleo.preparar(this)
    }

    private fun listaMudou(linhas: List<Linha>) {
        avisos.lista(linhas)
        // Começou a rodar com o app já fora da tela: a mensagem que ele deixou indo ao sair.
        if (!avisos.naFrente && guarda.avisar == Avisar.NaHora && linhas.any { it.tom == Tom.Roda }) Servico.comecar(this)
    }
}

fun Context.vitral() = applicationContext as VitralApp
