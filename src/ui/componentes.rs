//! Componentes da linguagem visual do Vitral (o mini design system): cada peça tem um desenho
//! só, usado em todas as telas. `vitral --vitrine` mostra todos em todos os estados.

mod base;
mod codigo;
mod controles;
mod dialogo;
mod estado;
mod graficos;
mod listas;
pub mod fundo_vivo;
mod malha;
pub mod orbe;
pub mod metal;
pub mod rosto;
pub mod vista_viva;
mod paineis;
mod partes;
mod superficies;
mod textos;
pub mod vitrine;

pub use base::*;
pub use codigo::*;
pub use controles::*;
pub use dialogo::*;
pub use estado::*;
pub use graficos::*;
pub use listas::*;
pub use malha::*;
pub use paineis::*;
pub use partes::*;
pub use superficies::*;
pub use textos::*;
