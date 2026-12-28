# OBS Studio / Filters (subações)

Subações que ligam ou desligam filtros do OBS sem indicar o filtro.

## Set State of a Random Filter

- Classe: subação
- Código: 40
- Tipo: ObsSetRandomFilterState
- Categoria: OBS Studio/Filters
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Sorteia um filtro de uma fonte e o ativa, desativa ou alterna.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | Guardado na ação, mas não é lido. |
| Fonte | `sourceName` | A fonte de cujos filtros se sorteia. As variáveis são preenchidas primeiro. |
| Estado | `state` | Ativar, Desativar ou Alternar, guardado como 0, 1, 2. |

### Argumentos

Nenhum valor definido.

### Observações

- Se a fonte não tem filtros, nada muda.
