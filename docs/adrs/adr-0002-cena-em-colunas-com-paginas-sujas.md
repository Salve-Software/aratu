# ADR-0002: Cena em Colunas, com Slots Estáveis e Páginas Sujas

**Status:** Aprovado
**Data:** 2026-12-19
**Versão:** 1.0

---

## Contexto

**Problema Identificado:**
A tese do Aratu é fazer menos trabalho por frame que o nativo. Para isso, o custo de um frame
precisa seguir o tamanho da **mudança**, e não o tamanho da cena. Uma cena de 100 mil quads
em que um se move não pode custar 100 mil quads.

**Requisitos:**

- Mover um quad envia à GPU uma fração fixa e pequena de dados
- Rolar ou arrastar um grupo inteiro não toca nenhum quad
- A cena não depende da GPU, para virar snapshot em disco e atravessar threads

---

## Decisão

- **Colunas.** Cada camada guarda um `Vec` por campo: `rects` (posição e tamanho, muda muito)
  e `styles` (cor, raio, borda; muda pouco). Cada coluna tem o seu buffer na GPU.
- **Slots estáveis.** Um quad fica no mesmo slot a vida toda. `QuadId` é slot mais geração;
  remover incrementa a geração, e o slot liberado por último é reusado primeiro.
- **Páginas sujas.** Um bit para cada 64 slots de cada coluna. O renderizador envia só as
  páginas marcadas, juntando as vizinhas numa escrita.
- **Offset por camada.** A translação da camada vai num uniform de 32 bytes, e o vertex shader
  soma. Scroll e pan não mexem em rect nenhum.
- **Slot livre é rect vazio**, que o vertex shader colapsa.

Medido nos testes de `crates/aratu-render/tests/quads.rs` e no exemplo `rects`
(MacBook M4, 2026-12-19):

| Mudança                                   | Bytes enviados | Escritas |
| ----------------------------------------- | -------------: | -------: |
| Mover 1 quad entre 10 mil                 |          1.024 |        1 |
| Mover a camada inteira                    |             32 |        1 |
| Remover 1 quad                            |    até 1.024   |        1 |
| `rects --auto`, 100 mil quads, por frame  |             48 |        2 |
| Primeiro frame, 100 mil quads             |      3.200.096 |        6 |

---

## Alternativas Consideradas

- **`Vec` de structs reenviado inteiro a cada frame.** É o mais simples, e custa 3,2 MB por
  frame com 100 mil quads, mude um ou mudem todos.
- **Uma faixa suja só (menor e maior slot alterado).** Duas mudanças distantes reenviariam
  quase a coluna toda. O bitset de páginas limita o desperdício a 1 KiB por página tocada e
  ocupa 25 palavras para 100 mil slots.
- **Reconstruir a cena a cada frame**, como faz o GPUI do Zed. Simples e sem estado, mas o
  custo volta a ser proporcional à cena.
- **Rect e estilo no mesmo buffer.** Cada movimento reenviaria cor, raio e borda que não
  mudaram.

---

## Consequências

**Positivas:**

- Custo de frame proporcional à mudança, travado por testes que contam bytes
- Colunas são `Pod`: snapshot e cópia entre threads são `memcpy`

**Negativas:**

- **Ordem de pintura presa à ordem de slot.** Não existe inserir no meio da camada. Para
  levantar um quad (arrastar), o exemplo o move para uma camada de cima. Z-order fino entre
  irmãos vai precisar de outra técnica na árvore de nós. Sem mitigação por enquanto.
- **Slot livre continua sendo instância.** Uma camada que encolhe muito desenha buracos até
  eles serem reusados. Compactação fica para quando medirmos que dói.
- **Hit test é varredura linear** das colunas. Serve para o spike; a árvore de nós traz índice
  espacial.

---

## Referências

- `crates/aratu-scene/src/layer.rs`, `crates/aratu-scene/src/dirty.rs`
- `crates/aratu-render/tests/quads.rs`
- ADR-0003
