# ADR-0008: Um Contrato de Backend, com Testes de Conformidade

**Status:** Aprovado
**Data:** 2026-12-19
**Versão:** 1.0

---

## Contexto

**Situação Atual:**
A ADR-0005 trouxe um segundo backend de GPU. Metal desenha nas plataformas Apple, wgpu nas
demais, e os dois precisam mostrar a mesma tela.

**Problema Identificado:**
Dois backends divergem em silêncio: um shader arredonda diferente, um envia a coluna inteira
onde o outro envia uma página. Sem uma definição única do que é "certo", cada correção teria
de ser lembrada duas vezes.

---

## Decisão

- **`aratu-render` não depende de GPU nenhuma.** Guarda o contrato (`WindowRenderer`,
  `Viewport`, `SyncStats`) e os testes de conformidade.
- **Os testes são genéricos sobre um `Stage`:** abrir um alvo fora da tela, sincronizar uma
  cena, ler os pixels de volta. A macro `conformance_tests!` declara um `#[test]` por caso
  para o backend que a invoca.
- **Cada caso confere pixels exatos e bytes enviados.** Os dois backends têm de mandar o mesmo
  número de bytes para a mesma mudança.
- **O shell escolhe o backend em tempo de execução** (`Backend::Auto`, `Metal`, `Wgpu`), o que
  permite comparar os dois no mesmo binário (`--backend`).

Doze casos hoje, oito de quads e quatro de glifos, passando nos dois backends.

---

## Alternativas Consideradas

- **Testes copiados em cada backend.** Foi como começou; a segunda cópia já teria divergido na
  primeira mudança de expectativa.
- **Imagens de referência em arquivo.** Cobrem mais área por teste, mas quebram a cada mudança
  de antialiasing e não dizem nada sobre bytes enviados. Servem para telas inteiras, mais
  adiante.
- **Só um backend, com o outro derivado por tradução de shader.** O wgpu já faz isso, e foi
  dele que saímos na ADR-0005.

---

## Consequências

**Positivas:**

- Backend novo (Vulkan direto, por exemplo) nasce com a lista do que precisa passar
- A contagem de bytes vira parte da definição de correto, não uma otimização opcional

**Negativas:**

- **Dois shaders escritos à mão** (MSL e WGSL) para cada primitiva. Mitigação: os testes de
  pixel.
- **Chamada dinâmica por frame** (`Box<dyn WindowRenderer>`): cinco chamadas indiretas, custo
  que não aparece na medição.
- **Os casos usam cores puras e bordas em pixel inteiro**, para a comparação ser exata. Não
  pegam diferença de antialiasing entre os backends.

---

## Referências

- `crates/aratu-render/`, `crates/aratu-metal/tests/quads.rs`, `crates/aratu-wgpu/tests/quads.rs`
- ADR-0004, ADR-0005
