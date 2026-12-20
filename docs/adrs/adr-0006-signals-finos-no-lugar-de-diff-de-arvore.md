# ADR-0006: Signals Finos no Lugar de Diff de Árvore

**Status:** Aprovado
**Data:** 2026-12-19
**Versão:** 1.0

---

## Contexto

**Problema Identificado:**
React, SwiftUI e Compose respondem a uma mudança de estado executando de novo a função do
componente e comparando a árvore nova com a antiga. O custo de uma mudança cresce com o
tamanho do componente, não com o tamanho da mudança. O Aratu precisa do contrário, pela mesma
razão da ADR-0002.

**Requisitos:**

- Mudar um valor roda só o código que leu aquele valor
- Um effect nunca vê estado pela metade (dois valores derivados da mesma origem, um novo e
  um velho)
- Handles copiáveis, para closures de UI não brigarem com o borrow checker
- Sem `unsafe`

---

## Decisão

`aratu-reactive`: signals, memos e effects com rastreamento automático de dependência.

- **A função do componente roda uma vez**, ao montar. Propriedade reativa é uma closure, que
  vira um effect ligado àquele elemento (`aratu-ui`).
- **Propagação em duas fases.** Uma escrita marca os dependentes diretos como sujos e os
  demais como "conferir"; cada effect, antes de rodar, atualiza os memos de que depende e só
  roda se algum deles mudou de valor. É o algoritmo do Reactively.
- **Handle é índice mais geração** num arena por thread. `Signal<T>` é `Copy`.
- **Dono.** Tudo o que nasce dentro de um effect ou de um `scope` morre quando ele roda de novo
  ou é liberado.
- **`set` compara** e não avisa ninguém se o valor é o mesmo; `update` sempre avisa.

Os testes de `crates/aratu-reactive/src/lib.rs` travam cada regra: o losango roda o effect uma
vez, o memo que não muda de valor não acorda quem depende dele, a dependência segue o ramo do
`if` que de fato rodou.

---

## Alternativas Consideradas

- **Diff de árvore virtual.** Mais gente conhece, e não pede cuidado com o que é reativo.
  Rejeitada pelo custo por mudança, que é o que o projeto ataca.
- **Runtime explícito passado por parâmetro**, em vez de um por thread. Testa-se com mais
  isolamento, mas todo `signal(0)` e todo `get()` carregariam o parâmetro. Como o cargo roda
  cada teste na sua thread, o isolamento já existe.
- **Colunas tipadas por `T`** no lugar de `Rc<dyn Any>` por valor. Tira uma alocação por
  signal e deixa os valores contíguos, ao custo de uma busca por tipo a cada leitura. Fica
  para quando um perfil mostrar signals no caminho quente.

---

## Consequências

**Positivas:**

- No exemplo `tiles`, virar um ladrilho roda uma closure e reenvia um quad
- O compilador de Rust não entra na conversa: closures capturam handles `Copy`

**Negativas:**

- **Um `Rc<dyn Any>` por valor.** Contraria a regra de "sem objeto por elemento", para signals
  apenas. Aceito enquanto forem centenas, não milhões.
- **Ler um signal fora de closure não cria dependência**, e o erro é silencioso: a tela só não
  atualiza. Mitigação futura: lint ou a macro `view!`.
- **Uma thread só.** O runtime é `thread_local`; signals não atravessam threads.
- **Pânico dentro de um effect deixa o runtime travado**, com o observador antigo ativo. Sem
  mitigação por enquanto.
- **Um effect que escreve num signal que ele mesmo lê não roda de novo.** É de propósito, para
  não entrar em laço, e pode surpreender.

---

## Referências

- `crates/aratu-reactive/`, `crates/aratu-ui/src/host.rs`
- ADR-0002
