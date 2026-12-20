# ADR-0005: Backend Metal Direto nas Plataformas Apple

**Status:** Aprovado
**Data:** 2026-12-19
**Versão:** 1.0

---

## Contexto

**Situação Atual:**
O renderizador usa wgpu (ADR-0004). O primeiro benchmark contra AppKit
(`docs/benchmarks/2026-12-19-macos-rects.md`) mostrou que o Aratu ganha com folga em cena
grande e perde em cena de tamanho real.

**Problema Identificado:**
Com 1.000 quads, no MacBook M4:

| Medida                     | aratu   | appkit-layers |
| -------------------------- | ------: | ------------: |
| CPU do processo, 600 frames | 0,93 s | 0,34 s        |
| Pico de memória            | 178 MB  | 17 MB         |
| Intervalo entre frames p99 | 9,20 ms | 8,36 ms       |

As três perdas vêm da camada de GPU e do laço de frames, não da cena:

- 89 MB de memória de GPU fixa, em blocos de 2 MB, que surgem no primeiro `write_buffer`.
  Em Metal puro, só buffer `storageModePrivate` como destino de cópia produz esses blocos;
  com buffer compartilhado o processo inteiro fica em 5 MB.
- 45 MB de três drawables de 2400 x 1600.
- Cerca de 0,4 ms por frame na thread principal para dois draw calls, mais threads auxiliares.
- Laço dirigido por `request_redraw`, e não por display link.

**Requisitos:**

- Ganhar do `appkit-layers` com 1.000 quads em CPU do processo, memória e cadência
- Manter a vantagem com 10 mil e 100 mil
- Os testes de pixel continuam passando, sem mudar a cena nem a API do renderizador

---

## Decisão

Escrever um backend Metal para iOS e macOS, atrás da mesma interface do renderizador:

- buffers de instância e uniform em `storageModeShared`, escritos direto na memória mapeada,
  sem buffer intermediário nem blit
- dois drawables (`maximumDrawableCount = 2`)
- laço de frames dirigido por `CADisplayLink`
- shader em MSL, compilado no build quando possível

O wgpu continua sendo o backend do Android (Vulkan) e dos testes até haver número que
justifique trocá-lo lá também.

### Resultado

Implementado em `crates/aratu-metal`, com os mesmos oito testes de pixel do backend wgpu.
Medido com 1.000 quads no `pan` (`docs/benchmarks/2026-12-19-macos-rects-metal.md`):

| Medida                              | wgpu    | Metal   | appkit-layers |
| ----------------------------------- | ------: | ------: | ------------: |
| Trabalho na thread principal p50    | 392 µs  | 127 µs  | 285 µs        |
| CPU do processo, 600 frames         | 0,84 s  | 0,52 s  | 0,33 s        |
| Pico de memória                     | 175 MB  | 109 MB  | 17 MB         |
| Intervalo entre frames p99          | 9,01 ms | 9,00 ms | 8,36 ms       |

Dois requisitos foram cumpridos por inteiro: a vantagem com 10 mil e 100 mil quads se manteve,
e os testes de pixel passam nos dois backends. O primeiro foi cumprido em parte. A thread
principal agora trabalha menos que a do AppKit em todos os tamanhos, e o CPU do processo ganha
quando os quads se mexem. O CPU com a cena só se deslocando e a memória continuam atrás.

A memória não tem como passar no macOS: um app Swift mínimo com uma janela `CAMetalLayer`
ocupa 101 MB neste Mac, 49 deles num pool fixo do driver que aparece com a janela, e não só
com buffer privado como o Contexto supunha. O laço por display link ficou para depois.

---

## Alternativas Consideradas

- **Ficar no wgpu e ajustar.** `MAPPABLE_PRIMARY_BUFFERS` com `MAP_WRITE` nos buffers não
  tirou os 89 MB, e `MemoryHints::MemoryUsage` também não. O caminho de escrita do wgpu passa
  sempre por buffer intermediário e blit.
- **wgpu-hal.** Tira a validação, mas mantém a escolha de buffer privado e o modelo de
  comandos do wgpu. API instável entre versões.
- **Aceitar o piso.** Flutter e outros frameworks que desenham na GPU também pagam drawables
  próprios. Rejeitada: a meta do projeto é ganhar do nativo, e hoje perdemos na cena real.

---

## Consequências

**Positivas:**

- Memória e CPU por frame passam a depender do que o Aratu faz, não do que o wgpu faz
- Controle do instante de apresentação e do número de drawables

**Negativas:**

- **`unsafe` entra no projeto.** Chamar Metal e Objective-C a partir do Rust exige `unsafe`.
  Mitigação: crate próprio e pequeno, `// SAFETY:` em cada bloco, o resto do workspace segue
  com `unsafe_code = "forbid"`.
- **Dois backends para manter**, e dois shaders (MSL e WGSL) que precisam dar o mesmo pixel.
  Mitigação: os mesmos testes de pixel rodam nos dois.
- **Os drawables continuam sendo nossos.** 2 x 15 MB nessa janela é piso de qualquer
  framework que desenha a própria tela; num iPhone são cerca de 24 MB.

---

## Referências

- `docs/benchmarks/2026-12-19-macos-rects.md`
- ADR-0004
