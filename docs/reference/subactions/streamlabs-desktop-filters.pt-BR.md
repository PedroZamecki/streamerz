# Streamlabs Desktop / Filters (subações)

Filtros de fontes no Streamlabs Desktop, sorteados. Rodam em uma conexão com o Streamlabs Desktop.

## Set State of a Random Filter

- Classe: subação
- Código: 411
- Tipo: Set State of a Random Filter
- Categoria: Streamlabs Desktop/Filters
- Requisitos: uma conexão com o Streamlabs Desktop

Sorteia um dos filtros de uma fonte e o mostra, esconde ou alterna.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | O ID da conexão com o Streamlabs Desktop. Vazio: a conexão padrão. |
| Cena (vazio: a atual) | `sceneName` | O nome da cena. Vazio: a cena ativa. |
| Fonte | `sourceName` | O nome da fonte. |
| Estado | `state` | 0 Visível, 1 Oculto, 2 Alternar. |

### Argumentos

Nenhum valor definido.

### Observações

- O filtro é sorteado de novo a cada execução. Uma fonte sem filtros não faz nada.
