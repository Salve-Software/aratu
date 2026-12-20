# Comentários

**Só doc comment (`///` e `//!`), de uma linha. Comentário `//` dentro do código é proibido.**

Não é preferência nem "use com moderação": é regra. Se você está pensando "mas este aqui é
importante", a resposta continua sendo não — o lugar dele é a mensagem de commit ou uma ADR.

Comentário é em **português**. Identificador, nome de arquivo e string de código continuam em
inglês.

## Onde o doc comment pode ficar

**Só no topo de uma declaração**, e a lista é fechada:

- crate ou módulo: `//!`, uma linha, no topo do arquivo
- struct, enum, trait e type alias
- função e método
- constante e static

Diz o que **aquela** coisa é ou de onde o valor veio. A maioria dos itens não precisa de
nenhum: se o nome e os tipos já dizem, não escreva.

```rust
/// Slots por página suja: mudar um quad reenvia no máximo uma página (1 KiB de rects).
pub const PAGE_SLOTS: usize = 64;
```

**Bloco de parágrafo é proibido**, inclusive em doc comment. Uma linha ou nada. Sem lista,
sem seção `# Examples`, sem `# Panics`.

## Doc comment no meio do código é proibido

Fora daquela lista, não existe caso. Nada dentro de função, entre duas linhas de um bloco, no
fim de uma linha. Isso vale para **campo de struct** e **variante de enum**: o doc fica em
cima do tipo, não em cima do campo.

```rust
// ❌ em cima do campo
pub struct Viewport {
    /// Quantos pixels físicos formam um pixel lógico.
    pub scale: f32,
}

// ❌ dentro da função
pub fn sync(&mut self, scene: &mut Scene) {
    // o viewport faz parte do uniform de toda camada
    let rewrite = self.viewport != Some(viewport);
}

// ✅ no topo do que está sendo declarado, e mais nada
/// Área de desenho em pixels físicos; `scale` é quantos deles formam um pixel lógico.
pub struct Viewport {
    pub scale: f32,
}
```

Shader segue a mesma regra: uma linha no topo do arquivo `.wgsl`, nada dentro.

Teste não tem comentário. O nome do teste diz o que ele prova, e a mensagem do `assert!` diz o
que aquele ponto confere.

## O que não é comentário

- `// SAFETY:` antes de um bloco `unsafe`. É convenção obrigatória da comunidade, e o clippy
  cobra (`undocumented_unsafe_blocks`).
- Atributo com motivo: `#[expect(clippy::too_many_arguments, reason = "mirrors the wgpu call")]`.
  Supressão sem `reason` não entra.
- Mensagem de `assert!` e de `expect("...")`. São strings, e em inglês.

## Onde o contexto vai

| O que é                                | Onde vai                             |
| -------------------------------------- | ------------------------------------ |
| Por que o código está assim            | mensagem de commit                   |
| Decisão com alternativa descartada     | `docs/adrs/`                         |
| Convenção que vale para o projeto      | `docs/contributing/`                     |
| Armadilha de GPU, driver ou plataforma | ADR, e o teste que trava a regressão |
| Número medido                          | `docs/benchmarks/`                   |

**Um teste vale mais que um comentário.** Se remover uma linha quebra algo, escreva o teste
que falha.

## Nome no lugar de comentário

Antes de querer explicar, renomeie.

```rust
// ❌
// evita reenviar tudo quando só um quad mudou
let pages = Vec::new();

// ✅
let dirty_pages = DirtyPages::default();
```
