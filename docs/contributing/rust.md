# Como escrevemos Rust

O jeito que os projetos grandes da comunidade escrevem hoje (rust-analyzer, Bevy, Zed, wgpu,
ruff). `docs/guia-rust.md` explica cada item para quem vem de TypeScript.

## Workspace

- **Um workspace, crates em `crates/`, sem aninhar.** Nome com prefixo `aratu-`.
- **Dependência em uma direção só.** Um crate nunca importa quem está acima dele
  (`architecture.md` tem o mapa).
- **Versão de dependência mora na raiz**, em `[workspace.dependencies]`. O crate declara
  `nome.workspace = true`.
- **`Cargo.lock` é commitado.**
- **Dependência nova precisa de motivo**, e de preferência é uma que a comunidade já usa. Cada
  crate a mais custa tempo de compilação e tamanho de binário.

## Módulos e API pública

- **`lib.rs` é a fachada:** declara módulos privados e reexporta com `pub use`. Quem usa o
  crate nunca escreve o caminho de um módulo interno.
- **Um conceito por arquivo.** Sem `mod.rs`: `layer.rs`, e `layer/` se precisar de filhos.
- **Privado por padrão.** `pub(crate)` antes de `pub`. Cada item público é uma promessa.
- **ID é newtype**, nunca `u32` solto: `LayerId`, `QuadId`.
- **Nomes seguem as API Guidelines:** getter sem `get_`, construtor `new` e `with_*`,
  conversões `as_`, `to_` e `into_`, tipos em `UpperCamelCase`, o resto em `snake_case`.
- **Derive o que couber:** `Debug` sempre; `Clone`, `Copy`, `PartialEq`, `Default` quando
  fizer sentido.

## Erros

- **Um enum de erro por crate, com `thiserror`.** Variante embrulha o erro de origem com
  `#[from]`; propaga-se com `?`.
- **`unwrap()` só em teste.** Em código de biblioteca, `expect("motivo")` apenas para
  invariante que o próprio código garante.
- **Mensagem de erro em inglês, minúscula, sem ponto final.**
- **`Option` para ausência esperada** (`layer.rect(id)` de um quad removido), `Result` para
  falha.

## Dados

- **Colunas no lugar de objetos.** Um `Vec` por campo, indexado por slot, em vez de
  `Vec<Struct>` com campos quentes e frios misturados.
- **Índice no lugar de referência.** Nada de `Rc<RefCell<T>>` para ligar elementos.
- **O que vai para a GPU é `Pod`** (`bytemuck`), com `#[repr(C)]` e sem padding implícito.
- **Conversão numérica explícita:** `u64::from(x)` quando não perde; `as` só quando truncar é
  a intenção.

## `unsafe`

Proibido no workspace (`lint.md`). Quando for inevitável: crate ou módulo próprio, o menor
possível, com `// SAFETY:` em cada bloco e teste rodando sob Miri.

## Edição e toolchain

Edição 2024, Rust estável. `let` encadeado em `if` (`if let Some(a) = x && let Some(b) = y`)
é o jeito de achatar condição aninhada.
