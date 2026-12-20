# Arquitetura

Framework de UI em Rust que desenha a tela inteira na GPU. Fronteira principal: **a cena não
conhece a GPU, e o renderizador não conhece a plataforma.**

```
crates/aratu-scene    o que está na tela, em colunas, e o que mudou
crates/aratu-render   GPU: buffers persistentes, pipelines, shaders
crates/aratu-shell    plataforma: janela, entrada, quando desenhar
examples/             apps de demonstração, que também são cenários de benchmark
bench/                braços nativos e scripts de medição
docs/adrs/            decisões
docs/benchmarks/      números medidos
```

Dependência em uma direção só: `aratu-scene` ← `aratu-render` ← `aratu-shell` ← app.

## Onde cada coisa mora

- Dado que a tela mostra → coluna em `aratu-scene`
- Tudo que chama wgpu → `aratu-render`
- Tudo que chama winit ou API de plataforma → `aratu-shell`
- Shader → arquivo `.wgsl` ao lado do módulo que o usa, embutido com `include_wgsl!`
- Exemplo → `examples/<nome>/`, com o app em `lib.rs` e os argumentos em `main.rs`
- Braço nativo de benchmark → `bench/<plataforma>/<braço>/`
- Número medido → `docs/benchmarks/`

## Regras de manutenção

- **A cena não depende de wgpu.** É ela que vai virar snapshot em disco, atravessar threads e
  rodar em teste sem placa de vídeo (ADR-0002).
- **Slot é estável, e ordem de slot é ordem de pintura dentro da camada.** Quad nunca muda de
  slot; o slot liberado por último é reusado primeiro. Z-order fino entre elementos vai exigir
  outra técnica quando a árvore de nós chegar (ADR-0002).
- **Slot livre é rect vazio.** O vertex shader colapsa quad com largura ou altura zero. Não
  use rect vazio para esconder elemento vivo esperando que ele ainda responda a toque.
- **Uma coluna, um buffer na GPU.** Posição muda muito e estilo muda pouco; juntos, cada
  movimento reenviaria o estilo (ADR-0002).
- **Mover a camada é uniform, não rect.** Scroll e pan mudam `Layer::set_offset`: 32 bytes,
  qualquer que seja o número de quads.
- **Mistura em espaço gama.** O alvo de desenho não tem sufixo sRGB, na janela e no offscreen,
  para a cor bater com UIKit, Android e navegadores (ADR-0003).
- **Shader compila em `QuadRenderer::new`.** Nenhum pipeline nasce durante um frame.
- **wgpu e winit são ponto de partida.** Ficam presos a um crate cada um para a troca por
  wgpu-hal e por shells próprios não vazar (ADR-0004).
- **O shell espera o drawable antes de chamar o app.** Assim o estado é lido o mais tarde
  possível antes de ir para a tela. Inverter a ordem soma até um frame de latência.
- **O relatório separa o primeiro frame do regime.** O primeiro envia a cena inteira; misturar
  os dois esconde o custo de abertura e infla o p99.
- **Exemplo é cenário de benchmark.** Todo exemplo aceita `--auto --frames N` e imprime o
  relatório, para o mesmo roteiro rodar nos braços nativos.
