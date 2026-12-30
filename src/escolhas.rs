//! As escolhas das Configurações com mais de dois valores, e o retrato delas que o desenho lê
//! (30/12/2026, dono: "melhora mais a parte de configuração e ter mais opções em todo o app").
//!
//! Cada escolha é um enum com o código que vai ao `config.json` e o nome da tela. Um código que
//! esta versão não conhece (o arquivo escrito por uma mais nova, ou à mão) vira o padrão daquela
//! escolha: com um enum comum do serde, ele derrubaria a configuração inteira. O primeiro
//! desenho de cada opção é o comportamento de antes dela, que é sempre o padrão.

use std::sync::{PoisonError, RwLock};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Uma escolha fechada: os valores na ordem da tela, o código gravado e o nome.
pub trait Escolha: Copy + PartialEq + Default + 'static {
    const TODAS: &'static [Self];
    /// O que vai ao `config.json`.
    fn codigo(self) -> &'static str;
    /// O nome na tela, em português: a chave da tradução (`i18n::traduzir`).
    fn nome(self) -> &'static str;

    fn do_codigo(codigo: &str) -> Option<Self> {
        Self::TODAS.iter().copied().find(|e| e.codigo() == codigo)
    }

    fn posicao(self) -> usize {
        Self::TODAS.iter().position(|e| *e == self).unwrap_or(0)
    }
}

macro_rules! escolhas {
    ($($(#[$doc:meta])* $nome:ident { $($(#[$d:meta])* $var:ident $codigo:literal $rotulo:literal),+ $(,)? })+) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
        pub enum $nome { $($(#[$d])* $var),+ }

        impl Escolha for $nome {
            const TODAS: &'static [Self] = &[$(Self::$var),+];

            fn codigo(self) -> &'static str {
                match self { $(Self::$var => $codigo),+ }
            }

            fn nome(self) -> &'static str {
                match self { $(Self::$var => $rotulo),+ }
            }
        }

        impl Serialize for $nome {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(self.codigo())
            }
        }

        impl<'de> Deserialize<'de> for $nome {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let valor = serde_json::Value::deserialize(d)?;
                Ok(valor.as_str().and_then(Self::do_codigo).unwrap_or_default())
            }
        }
    )+};
}

escolhas! {
    /// O que o Vitral mostra ao abrir.
    AoAbrir {
        /// As abas e os painéis de quando fechou.
        #[default]
        Arranjo "arranjo" "Como estava",
        /// Um painel só, na conversa mais recente.
        Ultima "ultima" "Última conversa",
        /// Um painel só, numa conversa nova.
        Nova "nova" "Nova conversa",
    }

    /// Como as horas aparecem.
    Relogio {
        #[default]
        H24 "24h" "24 h",
        H12 "12h" "12 h",
    }

    /// As seções da lista de conversas.
    Agrupar {
        #[default]
        Data "data" "Data",
        Pasta "pasta" "Pasta",
        Agente "agente" "Agente",
        Nada "nada" "Nada",
    }

    /// A ordem das conversas dentro de cada seção da lista.
    Ordem {
        #[default]
        Atividade "atividade" "Atividade",
        Criacao "criacao" "Criação",
        Nome "nome" "Nome",
    }

    /// A altura das linhas da lista.
    Densidade {
        Compacta "compacta" "Compacta",
        #[default]
        Normal "normal" "Normal",
        Folgada "folgada" "Folgada",
    }

    /// O tempo à direita de cada conversa na lista.
    TempoNaLista {
        /// "5 min", "3 h", "2 d".
        #[default]
        Ha "ha" "Há quanto tempo",
        /// "14:32" hoje, "12/10" antes.
        Hora "hora" "Hora",
        Nada "nada" "Não",
    }

    /// A largura da coluna das mensagens e da caixa.
    Largura {
        Estreita "estreita" "Estreita",
        #[default]
        Normal "normal" "Normal",
        Larga "larga" "Larga",
        Cheia "cheia" "Cheia",
    }

    /// O tamanho das imagens dentro da conversa.
    Imagens {
        Pequenas "pequenas" "Pequenas",
        #[default]
        Normais "normais" "Normais",
        Grandes "grandes" "Grandes",
    }

    /// O raciocínio do agente na conversa.
    Pensamento {
        #[default]
        Recolhido "recolhido" "Recolhido",
        Aberto "aberto" "Aberto",
        Escondido "escondido" "Escondido",
    }

    /// A saída de um comando na conversa.
    Saida {
        #[default]
        Recolhida "recolhida" "Recolhida",
        /// Só a do comando que falhou.
        SeFalhar "se_falhar" "Se falhar",
        Aberta "aberta" "Aberta",
    }

    /// A tecla que envia a mensagem.
    EnviarCom {
        #[default]
        Enter "enter" "Enter",
        /// O Enter quebra a linha.
        CtrlEnter "ctrl_enter" "Ctrl+Enter",
    }

    /// Quantos Esc param uma resposta.
    Esc {
        Um "um" "1 vez",
        /// Um só; dois quando parar custa trabalho (agentes no meio do turno).
        #[default]
        Automatico "automatico" "Automático",
        Dois "dois" "2 vezes",
    }

    /// Para onde vai o que se digita na barra do navegador e não é endereço.
    Buscador {
        #[default]
        DuckDuckGo "duckduckgo" "DuckDuckGo",
        Google "google" "Google",
        Bing "bing" "Bing",
        Brave "brave" "Brave Search",
        Startpage "startpage" "Startpage",
    }

    /// O navegador dentro da conversa, enquanto a IA mexe nele.
    Previa {
        /// A página, desenhando.
        #[default]
        AoVivo "ao_vivo" "Ao vivo",
        /// A linha com o que ela está fazendo.
        Linha "linha" "Uma linha",
        Nada "nada" "Não",
    }

    /// O aparelho que a visão de celular do navegador imita.
    Aparelho {
        Pequeno "360" "360 × 780",
        #[default]
        Medio "390" "390 × 844",
        Grande "430" "430 × 932",
        Tablet "820" "820 × 1180",
    }

    /// Quando o aviso do sistema faz som (no Windows quem decide é o sistema).
    Som {
        #[default]
        Nenhum "nenhum" "Não",
        /// Só o pedido de permissão e a queda.
        QuandoPrecisa "precisa" "Quando precisa",
        Sempre "sempre" "Sempre",
    }
}

impl Buscador {
    /// O endereço da busca, sem os termos.
    pub fn endereco(self) -> &'static str {
        match self {
            Buscador::DuckDuckGo => "https://duckduckgo.com/?q=",
            Buscador::Google => "https://www.google.com/search?q=",
            Buscador::Bing => "https://www.bing.com/search?q=",
            Buscador::Brave => "https://search.brave.com/search?q=",
            Buscador::Startpage => "https://www.startpage.com/sp/search?query=",
        }
    }
}

impl Aparelho {
    /// A largura, a altura e a densidade da tela que ele imita.
    pub fn tela(self) -> (u32, u32, f64) {
        match self {
            Aparelho::Pequeno => (360, 780, 3.),
            Aparelho::Medio => (390, 844, 3.),
            Aparelho::Grande => (430, 932, 3.),
            Aparelho::Tablet => (820, 1180, 2.),
        }
    }
}

/// As escolhas que o desenho consulta fundo demais para receber a configuração pela mão: o bloco
/// de código dentro de uma tabela, a hora no hover de um balão, a linha da lista. A janela tira o
/// retrato a cada desenho (`aplicar`), como já faz com a transparência e a letra da conversa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NaTela {
    pub largura: Largura,
    pub imagens: Imagens,
    pub hora_sempre: bool,
    pub quebrar_codigo: bool,
    pub trabalho_aberto: bool,
    pub pensamento: Pensamento,
    pub saida: Saida,
    pub diffs_abertos: bool,
    pub densidade: Densidade,
    pub tempo_na_lista: TempoNaLista,
    pub relogio: Relogio,
    pub previa: Previa,
}

impl NaTela {
    /// O de fábrica, em `const` para o global nascer com ele. Um teste confere com o `Default` da
    /// configuração.
    pub const PADRAO: NaTela = NaTela {
        largura: Largura::Normal,
        imagens: Imagens::Normais,
        hora_sempre: false,
        quebrar_codigo: false,
        trabalho_aberto: false,
        pensamento: Pensamento::Recolhido,
        saida: Saida::Recolhida,
        diffs_abertos: false,
        densidade: Densidade::Normal,
        tempo_na_lista: TempoNaLista::Ha,
        relogio: Relogio::H24,
        previa: Previa::AoVivo,
    };

    pub fn da(config: &crate::modelo::Config) -> NaTela {
        NaTela {
            largura: config.largura_da_conversa,
            imagens: config.imagens_na_conversa,
            hora_sempre: config.hora_sempre,
            quebrar_codigo: config.quebrar_codigo,
            trabalho_aberto: config.trabalho_aberto,
            pensamento: config.pensamento,
            saida: config.saida_de_comando,
            diffs_abertos: config.diffs_abertos,
            densidade: config.lista_densidade,
            tempo_na_lista: config.lista_tempo,
            relogio: config.relogio,
            previa: config.previa_do_navegador,
        }
    }
}

static NA_TELA: RwLock<NaTela> = RwLock::new(NaTela::PADRAO);

/// As escolhas do desenho de agora.
pub fn na_tela() -> NaTela {
    *NA_TELA.read().unwrap_or_else(PoisonError::into_inner)
}

/// Guarda o retrato novo; `true` se mudou (as vistas em cache precisam se refazer).
fn definir(novo: NaTela) -> bool {
    if na_tela() == novo {
        return false;
    }
    *NA_TELA.write().unwrap_or_else(PoisonError::into_inner) = novo;
    true
}

/// As escolhas que valem fora do motor, da configuração de agora: o retrato do desenho e os
/// programas de fora (o editor, o terminal e o navegador). A abertura do app e a janela, a cada desenho, chamam;
/// `true` se o desenho muda.
pub fn aplicar(config: &crate::modelo::Config) -> bool {
    crate::sistema::programas::usar(&config.editor, &config.terminal);
    crate::navegador::usar(crate::navegador::Escolhas::da(config));
    definir(NaTela::da(config))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{
        i18n::{Lingua, tem_traducao},
        modelo::Config,
    };

    /// Os códigos vão para o disco: dois iguais, ou um vazio, trocariam a escolha de alguém.
    fn conferir<E: Escolha + std::fmt::Debug + Serialize + for<'d> Deserialize<'d>>() {
        let mut codigos: Vec<&str> = E::TODAS.iter().map(|e| e.codigo()).collect();
        let total = codigos.len();
        assert!(codigos.iter().all(|c| !c.is_empty()));
        codigos.sort_unstable();
        codigos.dedup();
        assert_eq!(codigos.len(), total, "código repetido: {codigos:?}");
        for e in E::TODAS {
            let json = serde_json::to_string(e).unwrap();
            assert_eq!(serde_json::from_str::<E>(&json).unwrap(), *e);
            assert!(!e.nome().is_empty());
        }
        // Um código de uma versão mais nova, ou outro tipo no lugar, vira o padrão.
        assert_eq!(serde_json::from_str::<E>("\"do futuro\"").unwrap(), E::default());
        assert_eq!(serde_json::from_str::<E>("7").unwrap(), E::default());
        assert_eq!(serde_json::from_str::<E>("null").unwrap(), E::default());
    }

    #[test]
    fn toda_escolha_vai_ao_disco_e_volta() {
        conferir::<AoAbrir>();
        conferir::<Relogio>();
        conferir::<Agrupar>();
        conferir::<Ordem>();
        conferir::<Densidade>();
        conferir::<TempoNaLista>();
        conferir::<Largura>();
        conferir::<Imagens>();
        conferir::<Pensamento>();
        conferir::<Saida>();
        conferir::<EnviarCom>();
        conferir::<Esc>();
        conferir::<Buscador>();
        conferir::<Previa>();
        conferir::<Aparelho>();
        conferir::<Som>();
    }

    fn traduzida<E: Escolha>() {
        for e in E::TODAS {
            for lingua in [Lingua::Ingles, Lingua::Espanhol] {
                assert!(tem_traducao(lingua, e.nome()), "{} ({})", e.nome(), lingua.codigo());
            }
        }
    }

    /// Os nomes vão à tela por `traduzir(nome)`, que o teste dos `tr!` não vê. De fora ficam os que
    /// são os mesmos nas três línguas: as teclas, os buscadores e os aparelhos.
    #[test]
    fn toda_escolha_tem_traducao() {
        traduzida::<AoAbrir>();
        traduzida::<Relogio>();
        traduzida::<Agrupar>();
        traduzida::<Ordem>();
        traduzida::<Densidade>();
        traduzida::<TempoNaLista>();
        traduzida::<Largura>();
        traduzida::<Imagens>();
        traduzida::<Pensamento>();
        traduzida::<Saida>();
        traduzida::<Esc>();
        traduzida::<Previa>();
        traduzida::<Som>();
    }

    #[test]
    fn uma_escolha_desconhecida_nao_derruba_a_configuracao() {
        let c: Config = serde_json::from_value(serde_json::json!({
            "permissao": "manual", "largura_da_conversa": "gigante", "buscador": 3, "lista_agrupar": "pasta"
        }))
        .unwrap();
        assert_eq!((c.permissao.as_str(), c.largura_da_conversa, c.buscador, c.lista_agrupar), ("manual", Largura::Normal, Buscador::DuckDuckGo, Agrupar::Pasta));
    }

    #[test]
    fn o_retrato_de_fabrica_e_o_da_configuracao_de_fabrica() {
        assert_eq!(NaTela::PADRAO, NaTela::da(&Config::default()));
    }
}
