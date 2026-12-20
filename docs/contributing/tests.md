# Testes

`cargo test --workspace`. Todo módulo com lógica tem teste, e todo teste roda sem interação.

## Onde moram

- Teste de unidade → no mesmo arquivo, em `#[cfg(test)] mod tests`
- Teste que usa só a API pública do crate → `crates/<crate>/tests/`
- Teste de desenho → `crates/aratu-render/tests/`, na GPU de verdade

## Desenho se testa com pixel

O teste monta uma cena pequena, desenha offscreen e confere pixels exatos e bytes enviados.
O `Stage` de `crates/aratu-render/tests/quads.rs` é o modelo. Use cores puras (0 ou 255 por
canal) para a comparação ser exata, e um viewport não quadrado para pegar eixo invertido.

Em máquina sem GPU o teste **pula**, não falha: `Stage::new` devolve `None`.

## Desempenho se testa com contagem, não com relógio

Tempo varia com a máquina; bytes e draw calls não. A regra "o custo segue o tamanho da
mudança" é travada por teste que conta:

```rust
scene[layer].set_position(ids[5_000], 2.0, 200.0);
assert_eq!(stage.sync(&mut scene), SyncStats { bytes: PAGE_SLOTS as u64 * RECT_BYTES, writes: 1 });
```

Número de relógio vai para `docs/benchmarks/`, medido pelo protocolo de `performance.md`.

## Como escrever

- **O nome é uma frase que afirma o comportamento:** `moving_a_layer_uploads_only_its_uniform`,
  não `test_offset`.
- **Três casos:** o caminho feliz, o que **não** deve acontecer, e a borda.
- **Um comportamento por teste.** Se o nome precisa de "and", são dois testes.
- **Sem `unwrap()` escondendo o que falhou:** `assert_eq!` com mensagem no ponto que confere.
- **Correção de bug começa pelo teste que falha.**
