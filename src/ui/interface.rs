//! O desenho de uma interface A2UI na conversa (`a2ui.rs` tem o protocolo): cada superfície é uma
//! vista própria, que guarda o modelo de dados com o que o usuário mexeu (os campos ligados a um
//! caminho gravam nele na hora, como o protocolo pede) e os estados de cada campo. As mensagens
//! novas da IA entram por cima, uma vez cada (`sincronizar`). O clique num botão com ação vai à IA
//! como mensagem (`Motor::acao_da_interface`).

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::Duration,
};

use gpui_kit::component::{
    Disableable as _, h_flex,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    slider::{Slider, SliderEvent, SliderState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::{Value, json};

use super::{
    Janela,
    componentes::{TamanhoBotao, botao_fantasma, botao_primario, icone},
};
use crate::{
    a2ui::{self, Escopo, Estado},
    motor::Motor,
    tema::{Cores, Lucide, Tipo as _, altura, esp, r, raio},
};

/// Onde um componente está sendo desenhado: o item da lista (o caminho dele e o índice), a
/// profundidade e os componentes acima (um que aponte para si mesmo não roda para sempre).
#[derive(Clone, Default)]
struct Lugar {
    base: Option<String>,
    indice: Option<usize>,
    profundidade: usize,
    acima: Vec<String>,
}

/// Uma imagem da web: baixando, baixada (o arquivo) ou que não veio.
#[derive(Clone)]
enum Imagem {
    Baixando,
    Pronta(PathBuf),
    Falhou,
}

pub struct VistaDaInterface {
    motor: Entity<Motor>,
    janela: WeakEntity<Janela>,
    chat: String,
    superficie: String,
    pub(super) estado: Estado,
    /// Quantas mensagens da IA já entraram no estado.
    aplicadas: usize,
    campos: HashMap<String, Entity<InputState>>,
    textos: HashMap<String, Entity<TextareaState>>,
    reguas: HashMap<String, Entity<SliderState>>,
    abas: HashMap<String, usize>,
    imagens: HashMap<String, Imagem>,
    /// Os campos em que o usuário já mexeu: só eles mostram o erro da checagem.
    tocados: HashSet<String>,
    /// O botão que mandou a ação por último (diz "Enviado" do lado).
    enviado: Option<String>,
    pasta_das_imagens: PathBuf,
    _assinaturas: Vec<Subscription>,
}

impl VistaDaInterface {
    pub fn new(motor: Entity<Motor>, janela: WeakEntity<Janela>, chat: String, superficie: String, cx: &mut Context<Self>) -> Self {
        let pasta_das_imagens = motor.read(cx).pasta_do_cache().join("interfaces");
        VistaDaInterface {
            motor,
            janela,
            chat,
            superficie,
            estado: Estado { dados: json!({}), ..Default::default() },
            aplicadas: 0,
            campos: HashMap::new(),
            textos: HashMap::new(),
            reguas: HashMap::new(),
            abas: HashMap::new(),
            imagens: HashMap::new(),
            tocados: HashSet::new(),
            enviado: None,
            pasta_das_imagens,
            _assinaturas: Vec::new(),
        }
    }

    /// As mensagens da IA para esta superfície, em ordem: as novas entram no estado (o que o
    /// usuário escreveu num caminho que a IA não mexeu continua). Menos mensagens que as já
    /// aplicadas é a superfície recriada: começa do zero.
    pub fn sincronizar(&mut self, mensagens: &[Value], cx: &mut Context<Self>) {
        if mensagens.len() < self.aplicadas || (self.aplicadas > 0 && mensagens.first().is_some_and(|m| m.get("createSurface").is_none())) {
            self.estado = Estado { dados: json!({}), ..Default::default() };
            self.aplicadas = 0;
            self.tocados.clear();
        }
        if mensagens.len() == self.aplicadas {
            return;
        }
        for mensagem in &mensagens[self.aplicadas..] {
            if mensagem.get("createSurface").is_some() && self.aplicadas > 0 {
                self.estado = Estado { dados: json!({}), ..Default::default() };
            }
            self.estado.aplicar(mensagem);
        }
        self.aplicadas = mensagens.len();
        cx.notify();
    }

    fn escopo<'a>(&self, dados: &'a Value, lugar: &'a Lugar) -> Escopo<'a> {
        Escopo { dados, base: lugar.base.as_deref(), indice: lugar.indice }
    }

    /// A chave de um componente neste lugar: o mesmo componente repetido numa lista tem um estado
    /// por item.
    fn chave(id: &str, lugar: &Lugar) -> String {
        format!("{id}@{}", lugar.base.as_deref().unwrap_or(""))
    }

    /// O caminho absoluto a que uma propriedade está ligada (`{"@path": …}`), se está.
    fn ligado(prop: &Value, lugar: &Lugar) -> Option<String> {
        prop.get("@path").and_then(Value::as_str).map(|p| a2ui::absoluto(p, lugar.base.as_deref()))
    }

    fn gravar(&mut self, caminho: &str, valor: Value, cx: &mut Context<Self>) {
        a2ui::gravar(&mut self.estado.dados, caminho, valor);
        cx.notify();
    }

    fn montar(&mut self, id: &str, lugar: &Lugar, dados: &Value, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if lugar.profundidade > a2ui::MAX_PROFUNDIDADE || lugar.acima.iter().any(|a| a == id) {
            return div().into_any_element();
        }
        let Some(componente) = self.estado.componentes.get(id).cloned() else {
            // A peça que ainda não chegou (a IA manda aos poucos): um lugar vazio.
            return div().h(r(16.)).into_any_element();
        };
        let mut dentro = lugar.clone();
        dentro.profundidade += 1;
        dentro.acima.push(id.to_string());
        let esc = self.escopo(dados, lugar);
        let texto = |chave: &str| a2ui::texto(&a2ui::valor(&componente[chave], esc));
        let chave = Self::chave(id, lugar);
        match componente["component"].as_str().unwrap_or_default() {
            "Text" => {
                let t = texto("text");
                if componente["variant"].as_str() == Some("caption") {
                    div().metadado().text_color(Cores::tenue()).child(t).into_any_element()
                } else {
                    let id_do_texto = SharedString::from(format!("a2ui-{}-{}-{chave}", self.chat, self.superficie));
                    div().w_full().child(super::mensagens::markdown(id_do_texto, t, cx)).into_any_element()
                }
            }
            "Image" => self.imagem(&componente, &texto("url"), &texto("description"), window, cx),
            "Icon" => {
                let nome = texto("name");
                div().flex_none().text_color(Cores::tenue()).child(icone(icone_do_nome(&nome), 18., window)).into_any_element()
            }
            "Row" | "Column" | "List" => self.caixa(&componente, &dentro, dados, window, cx),
            "Card" => {
                let filho = componente["child"].as_str().unwrap_or_default().to_string();
                let corpo = self.montar(&filho, &dentro, dados, window, cx);
                v_flex()
                    .w_full()
                    .p(esp::E16)
                    .gap(esp::E8)
                    .rounded(raio::cartao())
                    .bg(Cores::cartao_elevado())
                    .border_1()
                    .border_color(Cores::linha())
                    .child(corpo)
                    .into_any_element()
            }
            "Tabs" => self.abas_de(&componente, &chave, &dentro, dados, window, cx),
            "Divider" => {
                if componente["axis"].as_str() == Some("vertical") {
                    div().w(px(1.)).h_full().min_h(r(16.)).bg(Cores::linha()).into_any_element()
                } else {
                    div().h(px(1.)).w_full().bg(Cores::linha()).into_any_element()
                }
            }
            "Button" => self.botao(id, &componente, &chave, lugar, &dentro, dados, window, cx),
            "TextField" => self.campo_de_texto(&componente, &chave, lugar, dados, window, cx),
            "CheckBox" => self.caixa_de_marcar(&componente, &chave, lugar, dados, window, cx),
            "ChoicePicker" => self.escolha(&componente, &chave, lugar, dados, window, cx),
            "Slider" => self.regua(&componente, &chave, lugar, dados, window, cx),
            "DateTimeInput" => self.data_e_hora(&componente, &chave, lugar, dados, window, cx),
            outro => div().metadado().text_color(Cores::tenue()).child(format!("({outro})")).into_any_element(),
        }
    }

    /// Os filhos de uma linha, coluna ou lista: os ids, ou o modelo repetido para cada item da lista
    /// no caminho.
    fn filhos(&mut self, lista: &Value, lugar: &Lugar, dados: &Value, window: &mut Window, cx: &mut Context<Self>) -> Vec<(Value, AnyElement)> {
        let mut saida = Vec::new();
        match lista {
            Value::Array(ids) => {
                for id in ids.iter().filter_map(Value::as_str) {
                    let comp = self.estado.componentes.get(id).cloned().unwrap_or_default();
                    let el = self.montar(id, lugar, dados, window, cx);
                    saida.push((comp, el));
                }
            }
            Value::Object(modelo) => {
                let (Some(caminho), Some(id)) = (modelo.get("path").and_then(Value::as_str), modelo.get("componentId").and_then(Value::as_str)) else {
                    return saida;
                };
                let absoluto = a2ui::absoluto(caminho, lugar.base.as_deref());
                let n = a2ui::ler(dados, &absoluto).as_array().map_or(0, Vec::len).min(a2ui::MAX_COMPONENTES);
                let comp = self.estado.componentes.get(id).cloned().unwrap_or_default();
                for i in 0..n {
                    let item = Lugar { base: Some(format!("{}/{i}", absoluto.trim_end_matches('/'))), indice: Some(i), ..lugar.clone() };
                    let el = self.montar(id, &item, dados, window, cx);
                    saida.push((comp.clone(), el));
                }
            }
            _ => {}
        }
        saida
    }

    fn caixa(&mut self, componente: &Value, dentro: &Lugar, dados: &Value, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tipo = componente["component"].as_str().unwrap_or_default();
        let deitada = tipo == "Row" || (tipo == "List" && componente["direction"].as_str() == Some("horizontal"));
        let filhos = self.filhos(&componente["children"], dentro, dados, window, cx);
        let justificar = componente["justify"].as_str().unwrap_or("start");
        let alinhar = componente["align"].as_str().unwrap_or(if deitada { "center" } else { "stretch" });
        let elementos: Vec<AnyElement> = filhos
            .into_iter()
            .map(|(comp, el)| {
                // O peso (como o flex-grow) e o "stretch" da linha fazem o filho crescer.
                if comp["weight"].as_f64().is_some_and(|w| w > 0.) || (deitada && justificar == "stretch") {
                    div().flex_1().min_w_0().child(el).into_any_element()
                } else if deitada {
                    div().min_w_0().child(el).into_any_element()
                } else {
                    el
                }
            })
            .collect();
        let base = if deitada { h_flex().gap(esp::E8) } else { v_flex().gap(if tipo == "List" { esp::E8 } else { esp::E12 }) };
        let base = match justificar {
            "center" => base.justify_center(),
            "end" => base.justify_end(),
            "spaceBetween" => base.justify_between(),
            "spaceAround" => base.justify_around(),
            "spaceEvenly" => base.justify_evenly(),
            _ => base.justify_start(),
        };
        let base = match alinhar {
            "start" => base.items_start(),
            "center" => base.items_center(),
            "end" => base.items_end(),
            _ => base.items_stretch(),
        };
        let base = base.w_full().when(deitada, |d| d.flex_wrap());
        base.children(elementos).into_any_element()
    }

    fn abas_de(&mut self, componente: &Value, chave: &str, dentro: &Lugar, dados: &Value, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let abas: Vec<Value> = componente["tabs"].as_array().cloned().unwrap_or_default();
        if abas.is_empty() {
            return div().into_any_element();
        }
        let escolhida = self.abas.get(chave).copied().unwrap_or(0).min(abas.len() - 1);
        let esc = self.escopo(dados, dentro);
        let titulos: Vec<AnyElement> = abas
            .iter()
            .enumerate()
            .map(|(n, aba)| {
                let titulo = a2ui::texto(&a2ui::valor(&aba["title"], esc));
                let ativa = n == escolhida;
                let chave = chave.to_string();
                div()
                    .id(SharedString::from(format!("aba-a2ui-{chave}-{n}")))
                    .px(esp::E12)
                    .py(esp::E6)
                    .rounded(raio::controle())
                    .cursor_pointer()
                    .text_size(r(13.))
                    .when(ativa, |d| d.bg(Cores::cartao_elevado()).text_color(Cores::forte()))
                    .when(!ativa, |d| d.text_color(Cores::tenue()).hover(|d| d.bg(Cores::hover())))
                    .child(titulo)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.abas.insert(chave.clone(), n);
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        let filho = abas[escolhida]["child"].as_str().unwrap_or_default().to_string();
        let corpo = self.montar(&filho, dentro, dados, window, cx);
        v_flex().w_full().gap(esp::E12).child(h_flex().gap(esp::E4).flex_wrap().children(titulos)).child(corpo).into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn botao(&mut self, id: &str, componente: &Value, chave: &str, lugar: &Lugar, dentro: &Lugar, dados: &Value, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let esc = self.escopo(dados, lugar);
        // A checagem que não passa desliga o botão.
        let falhas = a2ui::falhas(componente, esc);
        let filho = componente["child"].as_str().unwrap_or_default().to_string();
        let rotulo = self.estado.componentes.get(&filho).filter(|c| c["component"] == "Text").map(|c| a2ui::texto(&a2ui::valor(&c["text"], esc)));
        let primario = componente_variante(componente) == "primary";
        let (id, componente, lugar_da_acao) = (id.to_string(), componente.clone(), lugar.clone());
        let ao_clicar = cx.listener(move |this, _: &ClickEvent, window, cx| this.disparar(&id, &componente, &lugar_da_acao, window, cx));
        let botao = match rotulo {
            Some(rotulo) => {
                let id = SharedString::from(format!("botao-a2ui-{chave}"));
                let botao = if primario { botao_primario(id, None, rotulo, TamanhoBotao::Controle, window, cx) } else { botao_fantasma(id, None, rotulo, TamanhoBotao::Controle, window, cx) };
                botao.disabled(!falhas.is_empty()).on_click(ao_clicar).into_any_element()
            }
            None => {
                let corpo = self.montar(&filho, dentro, dados, window, cx);
                let desligado = !falhas.is_empty();
                div()
                    .id(SharedString::from(format!("botao-a2ui-{chave}")))
                    .px(esp::E12)
                    .py(esp::E6)
                    .rounded(raio::controle())
                    .when(primario, |d| d.bg(Cores::destaque()))
                    .when(!primario, |d| d.border_1().border_color(Cores::linha()))
                    .when(desligado, |d| d.opacity(0.5))
                    .when(!desligado, |d| d.cursor_pointer().hover(|d| d.bg(Cores::hover())).on_click(ao_clicar))
                    .child(corpo)
                    .into_any_element()
            }
        };
        let enviado = self.enviado.as_deref() == Some(chave);
        h_flex()
            .gap(esp::E8)
            .child(botao)
            .when(enviado, |d| d.child(h_flex().gap(esp::E4).metadado().text_color(Cores::tenue()).child(icone(Lucide::Check, 12., window)).child(tr!("Enviado"))))
            .into_any_element()
    }

    /// O clique num botão: a ação para a IA (vira mensagem no chat) ou a função local (abrir um
    /// endereço, no navegador do Vitral, na aba deste chat).
    fn disparar(&mut self, id: &str, componente: &Value, lugar: &Lugar, window: &mut Window, cx: &mut Context<Self>) {
        let dados = self.estado.dados.clone();
        let esc = self.escopo(&dados, lugar);
        if !a2ui::falhas(componente, esc).is_empty() {
            return;
        }
        let acao = &componente["action"];
        if let Some(evento) = acao.get("event") {
            let mensagem = a2ui::acao_para_a_ia(evento, &self.superficie, id, &self.estado, esc);
            let chat = self.chat.clone();
            self.motor.update(cx, |m, cx| m.acao_da_interface(&chat, mensagem, cx));
            self.enviado = Some(Self::chave(id, lugar));
            cx.notify();
        } else if let Some(chamada) = acao.get("functionCall") {
            if chamada["@call"].as_str() == Some("openUrl") {
                let url = a2ui::texto(&a2ui::valor(&chamada["args"]["url"], esc));
                if url.starts_with("https://") || url.starts_with("http://") {
                    let chat = self.chat.clone();
                    self.motor.update(cx, |m, cx| m.abrir_na_aba_do_chat(&chat, &url, cx));
                    let _ = self.janela.update(cx, |j, cx| j.ver_pagina_do_chat(&chat, window, cx));
                }
            } else {
                let _ = a2ui::valor(chamada, esc);
            }
        }
    }

    fn rotulo_de(&self, componente: &Value, esc: Escopo) -> Option<AnyElement> {
        let rotulo = a2ui::texto(&a2ui::valor(&componente["label"], esc));
        (!rotulo.trim().is_empty()).then(|| div().text_size(r(12.5)).font_weight(FontWeight::MEDIUM).text_color(Cores::texto()).child(rotulo).into_any_element())
    }

    fn erros_de(&self, componente: &Value, chave: &str, esc: Escopo) -> Option<AnyElement> {
        if !self.tocados.contains(chave) {
            return None;
        }
        let falhas = a2ui::falhas(componente, esc);
        (!falhas.is_empty()).then(|| div().metadado().text_color(Cores::vermelho()).child(falhas.join(" ")).into_any_element())
    }

    fn campo_de_texto(&mut self, componente: &Value, chave: &str, lugar: &Lugar, dados: &Value, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let esc = self.escopo(dados, lugar);
        let valor = a2ui::texto(&a2ui::valor(&componente["value"], esc));
        let caminho = Self::ligado(&componente["value"], lugar);
        let dica = a2ui::texto(&a2ui::valor(&componente["placeholder"], esc));
        let variante = componente["variant"].as_str().unwrap_or("shortText");
        let numero = variante == "number";
        let campo = if variante == "longText" {
            let estado = match self.textos.get(chave) {
                Some(e) => e.clone(),
                None => {
                    let e = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 10).placeholder(dica.clone()).default_value(valor.clone()));
                    self.ligar(&e, chave, caminho.clone(), false, window, cx);
                    self.textos.insert(chave.to_string(), e.clone());
                    e
                }
            };
            if !estado.read(cx).focus_handle(cx).is_focused(window) && estado.read(cx).value().as_ref() != valor {
                estado.update(cx, |c, cx| c.set_value(valor.clone(), window, cx));
            }
            Textarea::new(&estado).into_any_element()
        } else {
            let estado = match self.campos.get(chave) {
                Some(e) => e.clone(),
                None => {
                    let e = cx.new(|cx| InputState::new(window, cx).masked(variante == "obscured").placeholder(dica.clone()).default_value(valor.clone()));
                    self.ligar(&e, chave, caminho.clone(), numero, window, cx);
                    self.campos.insert(chave.to_string(), e.clone());
                    e
                }
            };
            if !estado.read(cx).focus_handle(cx).is_focused(window) && estado.read(cx).value().as_ref() != valor {
                estado.update(cx, |c, cx| c.set_value(valor.clone(), window, cx));
            }
            campo_de_uma_linha(Input::new(&estado).appearance(false)).into_any_element()
        };
        v_flex()
            .w_full()
            .gap(esp::E4)
            .children(self.rotulo_de(componente, esc))
            .child(campo)
            .children(self.erros_de(componente, chave, esc))
            .into_any_element()
    }

    /// O que o usuário escreve num campo vai para o caminho dele (número, no campo de número).
    fn ligar<T: EventEmitter<InputEvent>>(&mut self, campo: &Entity<T>, chave: &str, caminho: Option<String>, numero: bool, window: &mut Window, cx: &mut Context<Self>)
    where
        T: ValorDoCampo,
    {
        let chave = chave.to_string();
        self._assinaturas.push(cx.subscribe_in(campo, window, move |this, campo, evento: &InputEvent, _, cx| {
            if let InputEvent::Change = evento {
                let texto = campo.read(cx).valor_do_campo(cx);
                let Some(caminho) = caminho.as_deref() else { return };
                if a2ui::texto(a2ui::ler(&this.estado.dados, caminho)) == texto {
                    return;
                }
                this.tocados.insert(chave.clone());
                let valor = match texto.trim().replace(',', ".").parse::<f64>() {
                    Ok(n) if numero => json!(n),
                    _ => Value::String(texto),
                };
                this.gravar(caminho, valor, cx);
            }
        }));
    }

    fn caixa_de_marcar(&mut self, componente: &Value, chave: &str, lugar: &Lugar, dados: &Value, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let esc = self.escopo(dados, lugar);
        let marcado = a2ui::verdadeiro(&a2ui::valor(&componente["value"], esc));
        let caminho = Self::ligado(&componente["value"], lugar);
        let rotulo = a2ui::texto(&a2ui::valor(&componente["label"], esc));
        h_flex()
            .id(SharedString::from(format!("marcar-a2ui-{chave}")))
            .gap(esp::E8)
            .cursor_pointer()
            .child(quadradinho(marcado, false, window))
            .child(div().text_size(r(13.)).text_color(Cores::texto()).child(rotulo))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(caminho) = caminho.as_deref() {
                    this.gravar(caminho, Value::Bool(!marcado), cx);
                }
            }))
            .into_any_element()
    }

    fn escolha(&mut self, componente: &Value, chave: &str, lugar: &Lugar, dados: &Value, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let esc = self.escopo(dados, lugar);
        let escolhidos: Vec<String> = match a2ui::valor(&componente["value"], esc) {
            Value::Array(l) => l.iter().map(a2ui::texto).collect(),
            Value::Null => Vec::new(),
            outro => vec![a2ui::texto(&outro)],
        };
        let caminho = Self::ligado(&componente["value"], lugar);
        let varias = componente["variant"].as_str() == Some("multipleSelection");
        let fichas = componente["displayStyle"].as_str() == Some("chips");
        let opcoes: Vec<(String, String)> = componente["options"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|o| (a2ui::texto(&a2ui::valor(&o["label"], esc)), o["value"].as_str().unwrap_or_default().to_string()))
            .collect();
        let itens: Vec<AnyElement> = opcoes
            .into_iter()
            .enumerate()
            .map(|(n, (rotulo, valor))| {
                let marcado = escolhidos.contains(&valor);
                let (caminho, escolhidos, chave_t) = (caminho.clone(), escolhidos.clone(), chave.to_string());
                let clique = cx.listener(move |this, _, _, cx| {
                    let Some(caminho) = caminho.as_deref() else { return };
                    let novos: Vec<Value> = if varias {
                        let mut l = escolhidos.clone();
                        if marcado { l.retain(|v| *v != valor) } else { l.push(valor.clone()) }
                        l.into_iter().map(Value::String).collect()
                    } else {
                        vec![Value::String(valor.clone())]
                    };
                    this.tocados.insert(chave_t.clone());
                    this.gravar(caminho, Value::Array(novos), cx);
                });
                let id = SharedString::from(format!("opcao-a2ui-{chave}-{n}"));
                if fichas {
                    div()
                        .id(id)
                        .h(altura::BARRA)
                        .flex()
                        .items_center()
                        .px(esp::E12)
                        .rounded(raio::de(28.))
                        .cursor_pointer()
                        .text_size(r(12.5))
                        .border_1()
                        .when(marcado, |d| d.bg(Cores::destaque().opacity(0.18)).border_color(Cores::destaque()).text_color(Cores::forte()))
                        .when(!marcado, |d| d.border_color(Cores::linha()).text_color(Cores::texto()).hover(|d| d.bg(Cores::hover())))
                        .child(rotulo)
                        .on_click(clique)
                        .into_any_element()
                } else {
                    h_flex()
                        .id(id)
                        .gap(esp::E8)
                        .cursor_pointer()
                        .child(quadradinho(marcado, !varias, window))
                        .child(div().text_size(r(13.)).text_color(Cores::texto()).child(rotulo))
                        .on_click(clique)
                        .into_any_element()
                }
            })
            .collect();
        let lista = if fichas { h_flex().gap(esp::E6).flex_wrap().children(itens).into_any_element() } else { v_flex().gap(esp::E8).children(itens).into_any_element() };
        v_flex().w_full().gap(esp::E6).children(self.rotulo_de(componente, esc)).child(lista).children(self.erros_de(componente, chave, esc)).into_any_element()
    }

    fn regua(&mut self, componente: &Value, chave: &str, lugar: &Lugar, dados: &Value, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let esc = self.escopo(dados, lugar);
        let min = componente["min"].as_f64().unwrap_or(0.) as f32;
        let max = (componente["max"].as_f64().unwrap_or(100.) as f32).max(min + 0.001);
        let passo = componente["steps"].as_f64().filter(|s| *s > 0.).map_or(if max - min > 10. { 1. } else { (max - min) / 100. }, |s| (max - min) / s as f32);
        let valor = a2ui::numero(&a2ui::valor(&componente["value"], esc)).unwrap_or(min as f64) as f32;
        let caminho = Self::ligado(&componente["value"], lugar);
        let estado = match self.reguas.get(chave) {
            Some(e) => e.clone(),
            None => {
                let e = cx.new(|_| SliderState::new().min(min).max(max).step(passo).default_value(valor.clamp(min, max)));
                self._assinaturas.push(cx.subscribe(&e, move |this, _, evento: &SliderEvent, cx| {
                    let v = match evento {
                        SliderEvent::Change(v) | SliderEvent::Release(v) => v.end(),
                    };
                    if let Some(caminho) = caminho.as_deref() {
                        this.gravar(caminho, json!((v * 1000.).round() / 1000.), cx);
                    }
                }));
                self.reguas.insert(chave.to_string(), e.clone());
                e
            }
        };
        if (estado.read(cx).value().end() - valor).abs() > f32::EPSILON {
            estado.update(cx, |s, cx| s.set_value(valor.clamp(min, max), window, cx));
        }
        let mostrado = if (valor.fract()).abs() < 1e-6 { format!("{}", valor as i64) } else { a2ui::formatar_numero(valor as f64, 2, true) };
        v_flex()
            .w_full()
            .gap(esp::E6)
            .child(h_flex().justify_between().children(self.rotulo_de(componente, esc)).child(div().metadado().text_color(Cores::tenue()).child(mostrado)))
            .child(Slider::new(&estado).bg(Cores::destaque()).text_color(Cores::destaque()))
            .into_any_element()
    }

    /// Data e hora num campo de texto: no jeito daqui (dd/mm/aaaa e hh:mm), gravado em ISO 8601.
    fn data_e_hora(&mut self, componente: &Value, chave: &str, lugar: &Lugar, dados: &Value, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let esc = self.escopo(dados, lugar);
        let (com_data, com_hora) = (componente["enableDate"].as_bool().unwrap_or(true), componente["enableTime"].as_bool().unwrap_or(false));
        let padrao = match (com_data, com_hora) {
            (true, true) => "dd/MM/yyyy HH:mm",
            (false, true) => "HH:mm",
            _ => "dd/MM/yyyy",
        };
        let dica = match (com_data, com_hora) {
            (true, true) => tr!("dd/mm/aaaa hh:mm"),
            (false, true) => tr!("hh:mm"),
            _ => tr!("dd/mm/aaaa"),
        };
        let bruto = a2ui::valor(&componente["value"], esc);
        let mostrado = if bruto.is_null() || a2ui::texto(&bruto).is_empty() { String::new() } else { a2ui::formatar_data(&bruto, padrao) };
        let caminho = Self::ligado(&componente["value"], lugar);
        let estado = match self.campos.get(chave) {
            Some(e) => e.clone(),
            None => {
                let e = cx.new(|cx| InputState::new(window, cx).placeholder(dica).default_value(mostrado.clone()));
                let chave_t = chave.to_string();
                self._assinaturas.push(cx.subscribe_in(&e, window, move |this, campo, evento: &InputEvent, _, cx| {
                    if let InputEvent::Change = evento {
                        let texto = campo.read(cx).value().to_string();
                        if let (Some(caminho), Some(iso)) = (caminho.as_deref(), iso_da_data(&texto, com_data, com_hora)) {
                            this.tocados.insert(chave_t.clone());
                            this.gravar(caminho, Value::String(iso), cx);
                        }
                    }
                }));
                self.campos.insert(chave.to_string(), e.clone());
                e
            }
        };
        let escrito = estado.read(cx).value().to_string();
        let invalido = !escrito.trim().is_empty() && iso_da_data(&escrito, com_data, com_hora).is_none();
        if !estado.read(cx).focus_handle(cx).is_focused(window) && !mostrado.is_empty() && escrito != mostrado && !invalido {
            estado.update(cx, |c, cx| c.set_value(mostrado.clone(), window, cx));
        }
        v_flex()
            .w_full()
            .gap(esp::E4)
            .children(self.rotulo_de(componente, esc))
            .child(campo_de_uma_linha(Input::new(&estado).appearance(false)))
            .when(invalido, |d| d.child(div().metadado().text_color(Cores::vermelho()).child(tr!("Escreva como {exemplo}.", exemplo = dica_de(com_data, com_hora)))))
            .into_any_element()
    }

    fn imagem(&mut self, componente: &Value, url: &str, descricao: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (largura, altura, redonda): (Option<f32>, f32, bool) = match componente["variant"].as_str().unwrap_or("mediumFeature") {
            "icon" => (Some(24.), 24., false),
            "avatar" => (Some(40.), 40., true),
            "smallFeature" => (Some(80.), 80., false),
            "largeFeature" => (None, 280., false),
            "header" => (None, 160., false),
            _ => (Some(160.), 160., false),
        };
        let caixa = |d: Div| {
            let d = d.h(r(altura)).overflow_hidden().flex_none();
            let d = match largura {
                Some(l) => d.w(r(l)),
                None => d.w_full(),
            };
            if redonda { d.rounded_full() } else { d.rounded(raio::controle()) }
        };
        let vazio = |icone_: Lucide, texto: &str| {
            caixa(div()).bg(Cores::cartao_elevado()).flex().items_center().justify_center().text_color(Cores::apagado()).child(
                v_flex().items_center().gap(esp::E4).child(icone(icone_, 18., window)).when(!texto.is_empty() && altura >= 80., |d| d.child(div().metadado().text_center().child(texto.to_string()))),
            )
        };
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return vazio(Lucide::ImageOff, descricao).into_any_element();
        }
        match self.imagens.get(url).cloned() {
            Some(Imagem::Pronta(caminho)) => {
                let ajuste = match componente["fit"].as_str().unwrap_or("cover") {
                    "contain" | "scaleDown" => ObjectFit::Contain,
                    "fill" => ObjectFit::Fill,
                    "none" => ObjectFit::None,
                    _ => ObjectFit::Cover,
                };
                caixa(div()).child(super::componentes::imagem_na_moldura(caminho).when(redonda, |i| i.rounded_full()).when(!redonda, |i| i.rounded(raio::controle())).object_fit(ajuste)).into_any_element()
            }
            Some(Imagem::Falhou) => vazio(Lucide::ImageOff, descricao).into_any_element(),
            Some(Imagem::Baixando) => vazio(Lucide::Image, "").into_any_element(),
            None => {
                self.imagens.insert(url.to_string(), Imagem::Baixando);
                let (url, pasta) = (url.to_string(), self.pasta_das_imagens.clone());
                cx.spawn(async move |this, cx| {
                    let baixada = cx.background_executor().spawn({
                        let url = url.clone();
                        async move { baixar_imagem(&url, &pasta) }
                    });
                    let resultado = baixada.await;
                    let _ = this.update(cx, |v, cx| {
                        v.imagens.insert(url, resultado.map_or(Imagem::Falhou, Imagem::Pronta));
                        cx.notify();
                    });
                })
                .detach();
                vazio(Lucide::Image, "").into_any_element()
            }
        }
    }
}

/// O que um campo de uma ou de várias linhas diz agora.
pub trait ValorDoCampo {
    fn valor_do_campo(&self, cx: &App) -> String;
}

impl ValorDoCampo for InputState {
    fn valor_do_campo(&self, _: &App) -> String {
        self.value().to_string()
    }
}

impl ValorDoCampo for TextareaState {
    fn valor_do_campo(&self, _: &App) -> String {
        self.value().to_string()
    }
}

fn componente_variante(componente: &Value) -> &str {
    componente["variant"].as_str().unwrap_or("default")
}

/// O quadradinho da caixa de marcar (ou a bolinha da escolha de uma só).
fn quadradinho(marcado: bool, redondo: bool, window: &Window) -> Div {
    let base = div()
        .flex_none()
        .size(r(16.))
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .when(redondo, |d| d.rounded_full())
        .when(!redondo, |d| d.rounded(raio::de(4.)));
    if marcado {
        base.bg(Cores::destaque()).border_color(Cores::destaque()).child(if redondo {
            div().size(r(6.)).rounded_full().bg(gpui_kit::white()).into_any_element()
        } else {
            div().text_color(gpui_kit::white()).child(icone(Lucide::Check, 11., window)).into_any_element()
        })
    } else {
        base.border_color(Cores::tenue())
    }
}

fn dica_de(com_data: bool, com_hora: bool) -> &'static str {
    match (com_data, com_hora) {
        (true, true) => "25/12/2026 14:30",
        (false, true) => "14:30",
        _ => "25/12/2026",
    }
}

/// O que se escreveu (dd/mm/aaaa, hh:mm, ou já em ISO) em ISO 8601; `None` se não é data.
pub fn iso_da_data(texto: &str, com_data: bool, com_hora: bool) -> Option<String> {
    use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
    let t = texto.trim();
    if t.is_empty() {
        return None;
    }
    let data = |s: &str| NaiveDate::parse_from_str(s, "%d/%m/%Y").or_else(|_| NaiveDate::parse_from_str(s, "%Y-%m-%d")).ok();
    let hora = |s: &str| NaiveTime::parse_from_str(s, "%H:%M").ok();
    match (com_data, com_hora) {
        (true, true) => {
            if let Ok(d) = NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M") {
                return Some(d.format("%Y-%m-%dT%H:%M:00").to_string());
            }
            let (d, h) = t.split_once(' ')?;
            Some(data(d)?.and_time(hora(h.trim())?).format("%Y-%m-%dT%H:%M:00").to_string())
        }
        (false, true) => hora(t).map(|h| h.format("%H:%M").to_string()),
        _ => data(t).map(|d| d.format("%Y-%m-%d").to_string()),
    }
}

/// Baixa uma imagem da web para a pasta (uma vez por endereço), até 8 MB, em 15 s.
fn baixar_imagem(url: &str, pasta: &std::path::Path) -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut h);
    let arquivo = pasta.join(format!("{:016x}", h.finish()));
    if arquivo.exists() {
        return Some(arquivo);
    }
    let agente = ureq::Agent::config_builder()
        .user_agent(&format!("Vitral/{}", crate::atualizacao::VERSAO))
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .new_agent();
    let mut resposta = agente.get(url).call().ok()?;
    let bytes = resposta.body_mut().with_config().limit(8 * 1024 * 1024).read_to_vec().ok()?;
    // Só o que é imagem (o GPUI desenha PNG, JPEG, GIF, WebP, BMP, TIFF e SVG).
    let comeco = String::from_utf8_lossy(&bytes[..bytes.len().min(256)]).to_lowercase();
    if image::guess_format(&bytes).is_err() && !comeco.contains("<svg") {
        return None;
    }
    std::fs::create_dir_all(pasta).ok()?;
    std::fs::write(&arquivo, &bytes).ok()?;
    Some(arquivo)
}

/// O ícone do Vitral para cada nome do catálogo básico (os do Material); o que não há vira o "i".
fn icone_do_nome(nome: &str) -> Lucide {
    match nome {
        "accountCircle" => Lucide::CircleUserRound,
        "add" => Lucide::Plus,
        "arrowBack" => Lucide::ArrowLeft,
        "arrowForward" => Lucide::ArrowRight,
        "attachFile" => Lucide::Paperclip,
        "calendarToday" => Lucide::Calendar,
        "call" | "phone" => Lucide::Phone,
        "camera" => Lucide::Camera,
        "check" => Lucide::Check,
        "close" => Lucide::X,
        "delete" => Lucide::Trash,
        "download" => Lucide::Download,
        "edit" => Lucide::Pencil,
        "event" => Lucide::CalendarDays,
        "error" => Lucide::CircleAlert,
        "fastForward" => Lucide::FastForward,
        "favorite" => Lucide::Heart,
        "favoriteOff" => Lucide::HeartOff,
        "folder" => Lucide::Folder,
        "help" => Lucide::CircleQuestionMark,
        "home" => Lucide::House,
        "locationOn" => Lucide::MapPin,
        "lock" => Lucide::Lock,
        "lockOpen" => Lucide::LockOpen,
        "mail" => Lucide::Mail,
        "menu" => Lucide::Menu,
        "moreVert" => Lucide::EllipsisVertical,
        "moreHoriz" => Lucide::Ellipsis,
        "notificationsOff" => Lucide::BellOff,
        "notifications" => Lucide::Bell,
        "pause" => Lucide::Pause,
        "payment" => Lucide::CreditCard,
        "person" => Lucide::User,
        "photo" => Lucide::Image,
        "play" => Lucide::Play,
        "print" => Lucide::Printer,
        "refresh" => Lucide::RefreshCw,
        "rewind" => Lucide::Rewind,
        "search" => Lucide::Search,
        "send" => Lucide::Send,
        "settings" => Lucide::Settings,
        "share" => Lucide::Share2,
        "shoppingCart" => Lucide::ShoppingCart,
        "skipNext" => Lucide::SkipForward,
        "skipPrevious" => Lucide::SkipBack,
        "star" => Lucide::Star,
        "starHalf" => Lucide::StarHalf,
        "starOff" => Lucide::StarOff,
        "stop" => Lucide::Square,
        "upload" => Lucide::Upload,
        "visibility" => Lucide::Eye,
        "visibilityOff" => Lucide::EyeOff,
        "volumeDown" => Lucide::Volume1,
        "volumeMute" => Lucide::VolumeX,
        "volumeOff" => Lucide::Volume,
        "volumeUp" => Lucide::Volume2,
        "warning" => Lucide::TriangleAlert,
        _ => Lucide::Info,
    }
}

impl Render for VistaDaInterface {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.estado.apagada {
            return div().metadado().text_color(Cores::apagado()).child(tr!("Interface removida pela IA.")).into_any_element();
        }
        let dados = self.estado.dados.clone();
        let raiz = self.montar("root", &Lugar::default(), &dados, window, cx);
        // A raiz que já é um cartão fica sozinha: a moldura de fora seria uma caixa dentro de
        // outra.
        if self.estado.componentes.get("root").is_some_and(|c| c["component"] == "Card") {
            return div().w_full().child(raiz).into_any_element();
        }
        v_flex()
            .w_full()
            .p(esp::E16)
            .gap(esp::E12)
            .rounded(raio::cartao())
            .border_1()
            .border_color(Cores::linha())
            .bg(Cores::cartao_elevado().opacity(0.4))
            .child(raiz)
            .into_any_element()
    }
}

impl Janela {
    /// As vistas das interfaces de um chat em dia com o que a IA mandou (criadas na primeira vez).
    pub(super) fn preparar_interfaces(&mut self, motor: &Entity<Motor>, chat: &str, cx: &mut Context<Self>) {
        let superficies: Vec<a2ui::Superficie> = motor.read(cx).chat(chat).map(|c| c.interfaces.clone()).unwrap_or_default();
        for superficie in superficies {
            let chave = (chat.to_string(), superficie.id.clone());
            let vista = match self.interfaces.get(&chave) {
                Some(v) => v.clone(),
                None => {
                    let (motor, janela, chat, id) = (motor.clone(), cx.entity().downgrade(), chat.to_string(), superficie.id.clone());
                    let v = cx.new(|cx| VistaDaInterface::new(motor, janela, chat, id, cx));
                    self.interfaces.insert(chave, v.clone());
                    v
                }
            };
            vista.update(cx, |v, cx| v.sincronizar(&superficie.mensagens, cx));
        }
    }

    /// As interfaces que a chamada `item` criou, para a conversa mostrar no lugar dela.
    pub(super) fn interfaces_da_chamada(&self, chat: &crate::modelo::Chat, item: &crate::modelo::Item) -> Option<AnyElement> {
        let crate::modelo::Item::Ferramenta { id, nome, .. } = item else {
            return None;
        };
        if nome != crate::motor::interfaces::NOME_DA_CHAMADA {
            return None;
        }
        let vistas: Vec<AnyElement> = chat
            .interfaces
            .iter()
            .filter(|s| s.ancora == *id)
            .filter_map(|s| self.interfaces.get(&(chat.id.clone(), s.id.clone())))
            .map(|v| AnyView::from(v.clone()).into_any_element())
            .collect();
        (!vistas.is_empty()).then(|| v_flex().w_full().gap(esp::E12).py(esp::E8).children(vistas).into_any_element())
    }
}

/// A chamada criou uma interface (ela aparece no lugar da linha da chamada e parte a trilha).
pub(super) fn chamada_com_interface(chat: &crate::modelo::Chat, item: &crate::modelo::Item) -> bool {
    matches!(item, crate::modelo::Item::Ferramenta { id, nome, .. } if nome == crate::motor::interfaces::NOME_DA_CHAMADA && chat.interfaces.iter().any(|s| s.ancora == *id))
}

/// O campo de uma linha (o texto e a data): na altura do botão, com o fundo preto da caixa de
/// mensagem. No fundo de antes, quase da cor do cartão, o campo não aparecia, e o campo, o chip e
/// o botão tinham três alturas (30, 26 e 32) (segunda revisão, 11/12/2026).
fn campo_de_uma_linha(entrada: impl IntoElement) -> Div {
    // Sem folga própria: o `Input` já traz a dele (com a nossa, o texto entrava 18 px).
    div().h(altura::CONTROLE).flex().items_center().rounded(raio::controle()).bg(Cores::preto()).child(div().w_full().child(entrada))
}

#[cfg(test)]
mod testes {
    use super::iso_da_data;

    #[test]
    fn a_data_escrita_aqui_vira_iso() {
        assert_eq!(iso_da_data("25/12/2026", true, false).as_deref(), Some("2026-12-25"));
        assert_eq!(iso_da_data("2026-12-25", true, false).as_deref(), Some("2026-12-25"));
        assert_eq!(iso_da_data("14:30", false, true).as_deref(), Some("14:30"));
        assert_eq!(iso_da_data("25/12/2026 14:30", true, true).as_deref(), Some("2026-12-25T14:30:00"));
        assert_eq!(iso_da_data("31/02/2026", true, false), None);
        assert_eq!(iso_da_data("amanhã", true, false), None);
    }
}
