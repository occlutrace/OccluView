## OccluView Brazilian Portuguese catalog.
## Keys, attributes and variables must match en.ftl exactly.
## Brazilian Portuguese only; pt-PT and other variants do not use this catalog.

app-window-title = OccluView 3D Viewer
align-panel-title = Alinhar escaneamentos
meshedit-window-title = Edição de malhas

settings-language-label = Idioma
settings-language-auto = Idioma do sistema
settings-language-auto-current = Idioma do sistema — { $language }
settings-language-catalog-fallback = { $tag } não está disponível; o inglês será usado.
settings-language-save-error = Não deu para salvar o idioma. Tentando de novo…

about-title = Sobre o OccluView
about-tagline = Visualizador de escaneamentos dentais
about-version = Versão { $version }

update-window-title = Atualização do OccluView
update-available-title = Atualização disponível
update-available-body = Versão { $version } disponível
update-current-version = Você está na { $version }.
update-download = Baixar atualização
update-open-release = Abrir a página da versão
update-later = Depois
update-skip = Pular esta versão
update-skip-tooltip = Não oferecer mais esta versão; a próxima será oferecida
update-downloading = Baixando o OccluView { $version }
update-ready-title = OccluView { $version } pronto
update-ready-hint-windows =
    O OccluView será fechado.
    Instalador verificado. O OccluView vai fechar enquanto o Windows aplica a atualização.
update-ready-hint-other =
    O instalador será aberto.
    Pacote verificado. O instalador do sistema vai abrir — confirme lá.
update-install-close = Instalar e fechar
update-save-first =
    Salve as alterações primeiro.
    Salve as alterações e finalize a ferramenta ativa antes de instalar.
update-failed-title = Falha na atualização
update-dismiss = Dispensar

error-open-title = Não dá para abrir o arquivo
error-add-title = Não dá para adicionar o arquivo

## Help surface. Gesture mapping is fixed; key and button names are localized.

help-title = Controles de teclado e mouse
help-close = Fechar
help-gesture-rmb-drag = Arrastar BRD
help-gesture-mmb-drag = Arrastar BRM
help-gesture-wheel-pinch = Roda / pinça
help-gesture-mmb-click = Clique BRM
help-gesture-mmb-scene-tab = BRM: aba da cena
help-gesture-open = Ctrl/Command+O
help-gesture-undo = Ctrl/Command+Z
help-gesture-redo = Ctrl/Command+Y / Ctrl/Command+Shift+Z
help-gesture-delete = Del

help-basic-tools = Editar / Alinhar / Vista de corte
help-basic-sculpt = Adicionar/Remover / Suavizar
help-basic-close-scene = Fechar a cena pela aba ou pelo título
workspace-middle-close-hint = Clique central para fechar a cena
help-section-navigation = Navegação
help-section-tools = Ferramentas
help-section-mesh-editing = Edição de malhas
help-section-sculpt = Escultura
help-section-align-measure = Alinhamento e medição
help-section-cut-view = Vista de corte
help-section-layers-preview = Camadas e prévia do Explorer

help-hintline-navigation = Arrastar BRD orbita · BRM desloca · roda/pinça amplia · clique BRM foca
help-hintline-navigation-macos-pan = Arrastar BRD orbita · BRM desloca · rolagem do trackpad desloca · roda/pinça amplia · clique BRM foca
help-hintline-navigation-macos-zoom = Arrastar BRD orbita · BRM desloca · rolagem do trackpad altera o zoom · roda/pinça amplia · clique BRM foca
help-hintline-mesh-editing = Clique EQM seleciona · Shift+clique desmarca · retângulo · Ctrl+Z desfaz
help-hintline-sculpt = EQM esculpe · Shift troca o modo · Shift+roda tamanho · Ctrl+roda força
help-hintline-align = EQM posiciona · Ctrl/Command+arrastar gira · Shift+arrastar apaga · BRD desfaz
help-hintline-cut = EQM planta ou move · Ctrl+roda em Seção redimensiona · F inverte · Esc fecha
help-hintline-measure = EQM mede · BRD limpa · roda zoom · Esc fecha

help-hint-navigation-orbit-the-camera = Orbitar a câmera
help-hint-navigation-pan-the-camera = Deslocar a câmera
help-hint-navigation-pan-the-camera-2 = Deslocar a câmera
help-hint-navigation-zoom-toward-the-pointer = Zoom no ponteiro
help-hint-navigation-recenter-on-the-surface = Recentralizar na superfície
help-hint-navigation-recenter-on-the-surface-when-enabled = Recentralizar se ativado
help-hint-navigation-open-the-layer-or-scene-menu-when-stationary = Abrir o menu da camada ou cena com clique parado
help-hint-tools-open-a-file = Abrir um arquivo
help-hint-tools-open-cut-view = Abrir vista de corte
help-hint-tools-arm-the-ruler = Ativar a régua
help-hint-tools-arm-thickness = Ativar espessura
help-hint-tools-open-align = Abrir alinhamento
help-hint-tools-open-mesh-editing = Abrir edição de malhas
help-hint-mesh-editing-select-a-face = Selecionar uma face
help-hint-mesh-editing-unmark-a-face-or-screen-selection = Desmarcar face ou seleção
help-hint-mesh-editing-select-faces-in-a-screen-rectangle = Selecionar faces num retângulo
help-hint-mesh-editing-draw-a-freehand-selection-outline = Desenhar um contorno livre
help-hint-mesh-editing-close-and-apply-a-lasso-outline = Fechar e aplicar o laço
help-hint-mesh-editing-cancel-the-active-lasso-outline = Cancelar o laço ativo
help-hint-mesh-editing-select-all-visible-faces = Selecionar todas as faces visíveis
help-hint-mesh-editing-delete-selected-faces = Excluir as faces selecionadas
help-hint-mesh-editing-undo-the-last-mesh-edit = Desfazer a última edição
help-hint-mesh-editing-redo-the-last-mesh-edit = Refazer a última edição
help-hint-sculpt-choose-add-remove = Escolher adicionar/remover
help-hint-sculpt-choose-smooth = Escolher suavizar
help-hint-sculpt-sculpt-under-the-brush = Esculpir sob o pincel
help-hint-sculpt-remove-or-strengthen-the-active-brush-mode = Remover ou reforçar o modo ativo
help-hint-sculpt-gentle-relax = Segure Ctrl/⌘+Shift ao arrastar para suavizar pequenos detalhes da superfície.
help-hint-sculpt-change-brush-size = Mudar o tamanho do pincel
help-hint-sculpt-change-brush-intensity = Mudar a força do pincel
help-hint-align-measure-place-an-alignment-point-or-measurement-point = Posicionar ponto de alinhamento ou medição
help-hint-align-measure-end-a-ruler-on-a-ruler-line = Após o primeiro ponto, terminar a régua em uma linha de medição; essa ponta desliza ao longo da linha
help-hint-align-measure-switch-between-any-angle-and-90 = Alternar entre qualquer ângulo e 90° em relação à linha
help-hint-align-measure-rotate-a-scan-in-align-s-manual-mode = Girar um escaneamento no modo manual
help-hint-align-measure-erase-an-align-exclusion-region = Apagar uma região de exclusão
help-hint-align-measure-change-align-exclusion-brush-size = Mudar o tamanho do pincel de exclusão
help-hint-align-measure-undo-the-last-alignment-point-when-stationary = Desfazer o último ponto com clique parado
help-hint-align-measure-clear-measurements-when-stationary = Limpar medições com clique parado
help-hint-align-measure-close-the-active-measurement-tool = Fechar a ferramenta de medição ativa
help-hint-cut-view-plant-or-move-the-cut-disc = Plantar ou mover o disco
help-hint-cut-view-change-disc-size = Mudar o tamanho do disco
help-hint-cut-view-zoom-the-section-view = Zoom da vista de corte
help-hint-cut-view-flip-the-kept-half-while-planted = Inverter a metade mantida
help-hint-cut-view-unplant-the-disc-or-close-cut-view = Soltar o disco ou fechar a vista
help-hint-layers-preview-hide-the-layer-under-the-pointer = Ocultar a camada sob o ponteiro
help-hint-layers-preview-restore-the-last-hidden-layer = Restaurar a última camada oculta
help-hint-layers-preview-toggle-layer-translucency = Alternar a translucidez
help-hint-layers-preview-orbit-the-preview-model = Orbitar o modelo
help-hint-layers-preview-zoom-the-preview-model = Zoom do modelo
help-hint-layers-preview-frame-the-preview-model = Enquadrar o modelo
help-hint-layers-preview-toggle-preview-wireframe = Alternar o wireframe

## Toolbar, empty state.

toolbar-open-label = Abrir
toolbar-open-hint = Abrir arquivos 3D ({ $shortcut })
dialog-filter-3d-files = Arquivos 3D
toolbar-recent-hint = Arquivos recentes
toolbar-add-label = Adicionar
toolbar-add-hint = Adicionar arquivos à cena
toolbar-cut-label = Vista de corte
toolbar-cut-hint = Cortar o modelo por um plano ({ $shortcut })
toolbar-cut-unavailable = O corte precisa de uma camada visível
cut-blocked-by-edit = Conclua a edição da malha antes de abrir o corte
toolbar-ruler-label = Régua
toolbar-ruler-hint = Medir distância: dois pontos no modelo ({ $shortcut })
toolbar-thickness-label = Espessura
toolbar-thickness-hint = Sondar a espessura: um ponto na parede ({ $shortcut })
toolbar-measure-needs-layer = Medir precisa de camada visível
toolbar-align-label = Alinhar
toolbar-align-hint = Juntar dois escaneamentos: um ponto em cada ({ $shortcut })
toolbar-edit-label = Editar
toolbar-edit-open = Edição de malhas aberta
toolbar-edit-hint = Edição de malhas: seleção e escultura ({ $shortcut })
toolbar-settings-label = Ajustes
toolbar-settings-hint = Abrir preferências

empty-open-file = Abrir um arquivo 3D
empty-formats-hint = STL · PLY · OBJ · GLB · OFF — ou solte arquivos aqui

## Loading and export.

load-queued = { $count ->
    [one] { $count } camada na fila
   *[other] { $count } camadas na fila
}
load-opening = { $count ->
    [one] Abrindo { $count } arquivo…
   *[other] Abrindo { $count } arquivos…
}
load-adding = { $count ->
    [one] Adicionando { $count } arquivo…
   *[other] Adicionando { $count } arquivos…
}
load-open-failed-start = Falha ao abrir: carregador não iniciou
load-add-failed-start = Falha ao adicionar: carregador não iniciou
load-loader-failed-summary = Não deu para iniciar o carregador de cena.
load-file-too-large = O arquivo tem { $size } GiB, acima dos { $limit } GiB lidos de uma vez
load-memory-budget-exceeded = A cena atual e estes arquivos precisam de cerca de { $size } GiB; o limite de importação é { $limit } GiB. Feche camadas ou carregue menos arquivos.
load-memory-needs-larger-computer = Abrir isto exige cerca de { $size } GiB de memória e neste computador o visualizador pode usar { $limit } GiB. Um computador com { $memory } GB de memória ou mais consegue abrir. Ou feche camadas e carregue menos arquivos.
load-action-failed-open = Falha ao abrir: { $detail }
load-action-failed-add = Falha ao adicionar: { $detail }
load-superseded-parked-open = Há uma abertura mais recente aguardando: responda primeiro ao aviso dela

export-nothing-visible = Nada visível para salvar
export-unsupported-format = Formato de saída não suportado
export-scene-saved = Cena salva: { $path }
export-scene-saved-unmerged = Cena salva (texturas não fundidas): { $path }
export-scene-failed-title = Não deu para salvar a cena
export-scene-failed-summary = Não deu para salvar a cena: { $detail }
export-layers-saved = { $written ->
    [one] Salva { $written } camada em { $dir }
   *[other] Salvas { $written } camadas em { $dir }
}
export-layers-saved-failed = { $written ->
    [one] Salva { $written } camada em { $dir }
   *[other] Salvas { $written } camadas em { $dir }
}; { $failed ->
    [one] { $failed } não foi gravado
   *[other] { $failed } não foram gravados
}
export-layers-saved-renamed = { $written ->
    [one] Salva { $written } camada em { $dir }
   *[other] Salvas { $written } camadas em { $dir }
}; { $renamed ->
    [one] { $renamed } arquivo renomeado para manter o existente
   *[other] { $renamed } arquivos renomeados para manter o existente
}
export-layers-saved-failed-renamed = { $written ->
    [one] Salva { $written } camada em { $dir }
   *[other] Salvas { $written } camadas em { $dir }
}; { $failed ->
    [one] { $failed } não foi gravado
   *[other] { $failed } não foram gravados
}; { $renamed ->
    [one] { $renamed } arquivo renomeado para manter o existente
   *[other] { $renamed } arquivos renomeados para manter o existente
}
mesh-exported-aligned = { $name } exportado alinhado como { $format }: { $path }
mesh-exported-aligned-warnings = { $name } exportado alinhado como { $format } (avisos: { $warnings }): { $path }
mesh-exported-unmoved = { $name } exportado (não movido) como { $format }: { $path }
mesh-exported-unmoved-warnings = { $name } exportado (não movido) como { $format } (avisos: { $warnings }): { $path }
mesh-warning-vertex-colors = cores de vértice não incluídas
mesh-warning-uvs = UVs não incluídos
mesh-warning-texture-image = imagem de textura não incluída
mesh-warning-vertex-alpha = o alfa dos vértices não foi gravado
mesh-export-warnings = Avisos de exportação: { $warnings }
mesh-export-failed-title = Não deu para exportar a camada
mesh-export-failed-summary = Não deu para exportar a camada: { $detail }

## Repair card and toasts.

repair-title = Reparo de malhas
repair-clean-headline = Nada para reparar — malha limpa
repair-line-welded = { $count ->
    [one] Soldado { $grouped } vértice duplicado
   *[other] Soldados { $grouped } vértices duplicados
}
repair-line-slivers = { $count ->
    [one] Removida { $grouped } face degenerada
   *[other] Removidas { $grouped } faces degeneradas
}
repair-line-duplicate-faces = { $count ->
    [one] Removida { $grouped } face duplicada
   *[other] Removidas { $grouped } faces duplicadas
}
repair-line-nonmanifold = { $count ->
    [one] Corrigida { $grouped } aresta não-manifold
   *[other] Corrigidas { $grouped } arestas não-manifold
}
repair-line-bowtie = { $count ->
    [one] Dividido { $grouped } vértice bowtie
   *[other] Divididos { $grouped } vértices bowtie
}
repair-line-reoriented = { $count ->
    [one] Reorientado { $grouped } triângulo
   *[other] Reorientados { $grouped } triângulos
}
repair-line-flipped = { $count ->
    [one] Virada { $grouped } parte invertida
   *[other] Viradas { $grouped } partes invertidas
}
repair-line-debris = { $count ->
    [one] Removida { $grouped } parte residual
   *[other] Removidas { $grouped } partes residuais
}
repair-line-pinholes = { $count ->
    [one] Fechado { $grouped } furo
   *[other] Fechados { $grouped } furos
}
repair-line-unused = { $count ->
    [one] Removido { $grouped } vértice inútil
   *[other] Removidos { $grouped } vértices inúteis
}
repair-open-rims = { $count ->
    [one] { $grouped } borda aberta (limite do escaneamento)
   *[other] { $grouped } bordas abertas (limite do escaneamento)
}
repair-skipped-rims = { $count ->
    [one] { $grouped } borda sem preencher (não simples)
   *[other] { $grouped } bordas sem preencher (não simples)
}
repair-copy-title = Relatório de reparo — { $layer }
repair-copy-before = Antes: { $vertices } vértices, { $triangles } triângulos
repair-copy-after = Depois: { $vertices } vértices, { $triangles } triângulos
repair-copy-welded = Vértices duplicados soldados
repair-copy-slivers = Faces degeneradas removidas
repair-copy-duplicate-faces = Faces duplicadas removidas
repair-copy-nonmanifold = Arestas não-manifold corrigidas
repair-copy-bowtie = Vértices bowtie divididos
repair-copy-reoriented = Triângulos reorientados
repair-copy-flipped = Partes invertidas viradas
repair-copy-debris = Partes residuais removidas
repair-copy-debris-faces = Faces residuais removidas
repair-copy-pinholes = Furos fechados
repair-copy-unused = Vértices inúteis removidos
repair-copy-open-rims = Bordas abertas restantes (limite do escaneamento)
repair-copy-skipped-rims = Bordas ignoradas (não simples)
repair-toast-welded = { $count ->
    [one] soldado { $count } vértice
   *[other] soldados { $count } vértices
}
repair-toast-slivers = { $count ->
    [one] removida { $count } face degenerada
   *[other] removidas { $count } faces degeneradas
}
repair-toast-duplicate-faces = { $count ->
    [one] { $count } face duplicada
   *[other] { $count } faces duplicadas
}
repair-toast-nonmanifold = { $count ->
    [one] corrigida { $count } aresta não-manifold
   *[other] corrigidas { $count } arestas não-manifold
}
repair-toast-bowtie = { $count ->
    [one] dividido { $count } bowtie
   *[other] divididos { $count } bowties
}
repair-toast-reoriented = { $count ->
    [one] reorientado { $count } triângulo
   *[other] reorientados { $count } triângulos
}
repair-toast-flipped = { $count ->
    [one] virada { $count } parte invertida
   *[other] viradas { $count } partes invertidas
}
repair-toast-debris = { $count ->
    [one] removida { $count } parte residual
   *[other] removidas { $count } partes residuais
}
repair-toast-pinholes = { $count ->
    [one] fechado { $count } furo
   *[other] fechados { $count } furos
}
repair-toast-unused = { $count ->
    [one] removido { $count } vértice inútil
   *[other] removidos { $count } vértices inúteis
}
repair-toast-skipped = { $count ->
    [one] { $count } borda pulada (não simples)
   *[other] { $count } bordas puladas (não simples)
}
repair-toast-done = Reparado { $layer }: { $parts }
repair-toast-clean-rims = Malha limpa: { $layer }, { $count ->
    [one] { $count } borda aberta
   *[other] { $count } bordas abertas
}
repair-toast-clean = Malha limpa: { $layer }
repair-edit-busy = Edição em curso
repair-units-unconfirmed = As unidades de { $layer } não estão confirmadas, então o tamanho é desconhecido. Confirme milímetros ou metros no menu desta camada e repare novamente
repair-edit-failed-title = Não deu para editar a camada
repair-edit-failed-summary = Não deu para editar a camada: { $detail }
edit-locked-status = { $status } (sem desfazer: snapshot grande demais)

## Layers overlay, layer menu, scene menu.

layers-title = Camadas
layers-count = { $count ->
    [one] { $count } camada
   *[other] { $count } camadas
}
layers-row-hide = Ocultar camada
layers-row-show = Mostrar camada
layers-row-opacity = Opacidade da camada
layers-row-remove = Remover camada

layer-menu-next-tint = Próximo matiz
layer-menu-hide-colors = Ocultar cores do escaneamento
layer-menu-show-colors = Mostrar cores do escaneamento
layer-menu-disable-texture = Desativar textura
layer-menu-show-texture = Mostrar textura
layer-menu-mesh-editing = Edição de malhas
layer-menu-split-bridge = Dividir ponte…
layer-menu-repair = Reparo de malhas
layer-menu-flip-normals = Inverter normais
layer-menu-export = Exportar camada…
layer-menu-hide-wireframe = Ocultar wireframe
layer-menu-show-wireframe = Wireframe sobreposto
layer-menu-remove = Remover camada

scene-menu-title = Cena
scene-menu-save = Salvar cena como…
scene-menu-save-each = Salvar cada camada…
scene-menu-reset = Redefinir posições
scene-menu-fit = Enquadrar vista

## Mesh editor palette.

meshedit-tab-edit = Edição de malhas
meshedit-tab-sculpt = Escultura
meshedit-cancel-session = Cancelar a sessão (reverte as edições)
meshedit-section-selection = Seleção
meshedit-section-edit-selection = Editar seleção
meshedit-section-close-holes = Fechar buracos
meshedit-section-sculpt = Escultura
meshedit-cell-lasso = Laço
meshedit-cell-lasso-hint = Contorno livre: clique posiciona, duplo-clique fecha · Shift desmarca
meshedit-cell-object = Objeto
meshedit-cell-object-hint = Clique num objeto inteiro de um STL com várias partes · Shift desmarca
meshedit-cell-surface = Superfície
meshedit-cell-surface-hint = Marcar só a superfície frontal visível
meshedit-cell-through = Através
meshedit-cell-through-hint = Marcar através da malha, incluindo as faces ocultas
meshedit-cell-all = Tudo
meshedit-cell-all-hint = Marcar todas as faces (Ctrl+A)
meshedit-cell-none = Nada
meshedit-cell-none-hint = Limpar a marcação
meshedit-cell-invert = Inverter
meshedit-cell-invert-hint = Trocar marcadas e desmarcadas
meshedit-cell-delete = Excluir
meshedit-cell-delete-hint = Excluir as faces marcadas
meshedit-cell-crop = Recortar
meshedit-cell-crop-hint = Manter só a área marcada, remover o resto
meshedit-cell-cut = Cortar
meshedit-cell-cut-hint = Mover as faces para uma malha nova — a original fica
meshedit-cell-separate = Separar
meshedit-cell-separate-hint = Dividir a região em uma malha por parte conexa
meshedit-cell-close-holes = Fechar buracos
meshedit-cell-close-holes-hint = Fechar buracos só com as faces vizinhas marcadas. As bordas do escaneamento ficam abertas.
meshedit-sculpt-addremove = Adicionar / Remover
meshedit-sculpt-addremove-hint = Depositar material arrastando; Shift escava. Ctrl/⌘+Shift suaviza pequenos detalhes da superfície. Shift+roda redimensiona, Ctrl+roda muda a força. Tecla: 1.
meshedit-sculpt-smooth = Suavizar
meshedit-sculpt-smooth-hint = Relaxar arrastando; Shift reforça o alisamento. Shift+roda redimensiona, Ctrl+roda muda a força. Tecla: 2.
meshedit-section-sculpt-tip = Ponta
meshedit-sculpt-tip-ball = Esfera
meshedit-sculpt-tip-ball-hint = Pegada redonda: máxima no centro e esmaecendo até a borda.
meshedit-sculpt-tip-knife = Lâmina
meshedit-sculpt-tip-knife-hint = Lâmina estreita que se alarga no sentido transversal ao traço.
meshedit-sculpt-tip-cylinder = Cilindro
meshedit-sculpt-tip-cylinder-hint = Pegada plana com borda suave, para nivelar uma face.

meshedit-slider-size = Tamanho
meshedit-slider-size-hint = Tamanho do pincel (Shift + roda)
meshedit-slider-force = Força
meshedit-slider-force-hint = Força do pincel (Ctrl + roda)
meshedit-limit-value = Perímetro máximo
meshedit-limit-label = limite
meshedit-limit-checkbox-hint = Limitar o reparo a bordas com perímetro até este valor
meshedit-limit-drag-hint = Desativado fecha todo buraco seguro da área; a borda fica aberta
meshedit-status-unsaved = Edições não salvas
meshedit-status-unsaved-hint = Pendente: Concluir aplica, Cancelar reverte
meshedit-status-hint-sculpt = Arraste para esculpir · BRD orbita
meshedit-status-hint-object = Clique num objeto para selecioná-lo inteiro · Shift desmarca
meshedit-status-hint-lasso = Clique contorna · duplo-clique fecha · Shift desmarca
meshedit-status-hint-default = Arraste uma caixa · Shift desmarca · Del exclui
meshedit-session-undo = Desfazer
meshedit-session-undo-hint = Desfazer a última edição (Ctrl+Z)
meshedit-session-redo = Refazer
meshedit-session-redo-hint = Refazer a edição desfeita (Ctrl+Y)
meshedit-session-cancel = Cancelar
meshedit-session-cancel-hint = Descartar todas as edições da sessão
meshedit-session-done = Concluir
meshedit-session-done-hint = Aplicar e fechar o editor

## Align Scans window.

align-tab-auto = Auto
align-tab-manual = Manual
align-constraint-free = Livre
align-constraint-free-hint = Arraste o escaneamento para qualquer lado
align-constraint-z = Vertical
align-constraint-z-hint = Arrastar só na vertical
align-constraint-xy = Plano
align-constraint-xy-hint = Arrastar só na horizontal
align-manual-drag-hint = Arraste um escaneamento para mover · Ctrl+arrastar gira em torno do centro seguindo o cursor; na borda ele rola
align-undo = Desfazer
align-undo-hint = Um passo atrás
align-redo = Refazer
align-redo-hint = Um passo à frente
align-prompt-moving = Clique no scan móvel
align-prompt-other = Mesmo ponto, outro scan
align-prompt-alternate = Clique pontos correspondentes
align-prompt-hint = Clique alternando nas mesmas posições das duas malhas
align-prompt-drag = Arraste um scan
align-prompt-more = Mais um par
align-orient-any = Livre
align-orient-facing = Oposta
align-orient-same = Igual
align-prompt-placed = { $count ->
    [one] { $count } seta posicionada
   *[other] { $count } setas posicionadas
}
align-back = Voltar
align-back-hint = Desfazer uma seta — botão direito faz o mesmo
align-clear = Limpar
align-clear-hint = Soltar as setas e escolher dois escaneamentos — ficam onde estão
align-fit-perform = Alinhar
align-fit-perform-hint = Mover a malha para as setas — mínimo duas setas
align-fit-refine = Ajuste fino
align-fit-refine-hint = Refine a pose aproximada atual nas superfícies correspondentes próximas. Posicione primeiro os pontos de forma aproximada, ou pule essa etapa se os escaneamentos já estiverem próximos. Confira o resultado antes de aceitar
align-max-influence = Influência máx.
align-max-influence-hint = Apenas a superfície dentro desta distância do escaneamento fixo é medida no mapa de desvio. Um valor alto pode piorar o resultado
align-orientation-match = A orientação deve coincidir
align-orientation-inverted = A orientação deve coincidir invertida
align-orientation-ignored = Orientação ignorada
align-orientation-either-hint = Aceita os dois lados. O cálculo costuma demorar mais
align-exclude = Excluir
align-exclude-hint = Pintar a superfície a ignorar
align-commit-cancel = Cancelar
align-commit-cancel-hint-moved = Devolver tudo e fechar — Ctrl+Z traz o alinhamento
align-commit-cancel-hint-clean = Fechar sem mudar nada
align-commit-done = Concluir
align-commit-done-hint = Manter o alinhamento e fechar — exporte para gravar

## Deviation map.

align-map-heatmap = Mapa de calor
align-map-heatmap-hint = Colorir um escaneamento pela distância ao outro
align-map-requires-refine = Execute o Ajuste fino primeiro
align-map-max = máx
align-map-min = mín
align-map-not-measured = não medido
align-map-not-measured-hint = Nenhuma superfície do outro escaneamento ao alcance destes vértices. Dente ou ponte num só escaneamento: normal, não erro — nada para medir.

## Align roles, brush, mask commands, align status lines.

align-pair-decided = { $moving } → { $fixed }
align-pair-guessed = { $moving } → { $fixed } (palpite)
align-pair-hint-decided = { $moving } move, { $fixed } fica
align-pair-hint-guessed = Sem cliques, palpite pela ordem de abertura. O primeiro clique decide: { $moving } move, { $fixed } fica
align-pair-swap = Trocar
align-pair-swap-hint = Ajustar ao contrário — as setas acompanham

align-brush-title = Pincel
align-brush-close = Fechar o pincel — as marcações são mantidas
align-brush-mesh-selection = Seleção de malha
align-brush-moving = Móvel
align-brush-fixed = Fixo
align-brush-both = Ambos
align-brush-both-hint = Pinte e aplique nos dois escaneamentos — a superfície sob o cursor recebe o traço
align-brush-size = Tamanho
align-brush-inverse = Apagar
align-brush-inverse-hint = Arrastar apaga em vez de marcar. Shift inverte de novo
align-brush-auto-radius = Raio auto
align-brush-auto-radius-hint = Raio mantido em cada ponta de seta
align-brush-size-status = Pincel { $size } mm
align-status-no-summary = Nenhuma superfície comparável

align-mask-fit-everywhere = Tudo
align-mask-fit-everywhere-hint = Limpar todas as marcas
align-mask-fit-everywhere-report =
    Marcas limpas
    ajuste no escaneamento todo
align-mask-fit-everywhere-report-one = { $name }: marcações apagadas
align-mask-fit-nowhere = Nada
align-mask-fit-nowhere-hint = Marcar a malha toda — ajuste sem efeito
align-mask-fit-nowhere-report =
    Malha toda marcada
    ajuste sem efeito
align-mask-fit-nowhere-report-one = { $name }: escaneamento inteiro excluído da correspondência
align-mask-invert = Inverter
align-mask-invert-hint = Marcar o desmarcado e vice-versa
align-mask-invert-report = Marcas invertidas
align-mask-invert-report-one = { $name }: marcações invertidas
align-mask-automatic = Auto
align-mask-automatic-hint = Ajustar só numa área pequena em cada ponta
align-mask-automatic-report = Ajuste nas pontas de seta
align-mask-automatic-report-one = { $name }: correspondência só em torno das pontas das setas
align-mask-automatic-empty =
    Correspondência em toda parte
    a região cobriu todo o escaneamento, então nada foi excluído

align-status-half-dropped = Seta pela metade descartada
align-status-turned = Par virado
align-status-cleared = Par limpo
align-status-two-scans = Dois escaneamentos à vista — um ponto em cada
align-status-no-surface =
    Sem superfície aí
    Nuvem de pontos não tem superfície para parear
align-status-moved = Ponto movido
align-status-wrong-scan =
    Terceiro scan
    Esse escaneamento não é do par — Limpe e recomece
align-status-one-scan = Um dos escaneamentos
align-status-place-first =
    Clique nos dois primeiro
    Posicione um ponto em cada escaneamento
align-status-scaled =
    Scan com escala
    Esse escaneamento tem escala aplicada, não alinhável
align-status-pose-refused =
    Scan indisponível
    Ajuste pronto, mas seu escaneamento sumiu
align-status-worker-unavailable =
    Alinhamento parado
    O processo de alinhamento parou — reinicie a ferramenta
align-fit-busy = Já existe um ajuste em andamento — a janela libera quando ele terminar
align-status-measure-dropped =
    Medição descartada
    o pincel tem as cores
align-status-measure-unavailable =
    Medição não aplicada
    o escaneamento mudou; execute o Ajuste fino novamente
align-status-map-elsewhere =
    Mapa de calor removido
    Mapa de calor removido: aqui a pose pode mudar — execute o Ajuste fino novamente para trazê-lo de volta

## Align result status lines.

align-status-measured = Mapa de calor atualizado
align-status-aligned-points = Alinhado por pontos
align-status-aligned =
    Alinhado pelos pontos
    execute o Ajuste fino para assentar as superfícies.
align-status-refined = Ajuste fino pronto
align-status-remeasure =
    { $reason }
    rode o Ajuste fino para medir de novo
align-status-settings-changed = Configurações de correspondência alteradas
align-status-visibility-changed = Visibilidade de um escaneamento selecionado alterada
align-drag-moving = Movendo { $name } à mão
align-drag-unrecorded =
    Fora do histórico
    Movido à mão, mas esta etapa não entrou no histórico — Ctrl+Z não a desfará
align-drag-moved =
    { $name }: movimento de { $moved } mm à mão
    (Ctrl+Z desfaz)
align-status-moved-hand = Movido à mão
align-status-scan-changed = O escaneamento mudou
align-status-hidden =
    Camada oculta
    { $name }. Mostre-a para alinhar contra ela
align-status-markings-changed = Marcas mudadas
align-status-place-arrow-first =
    Posicione uma seta
    Posicione ao menos uma seta antes de marcar

## Unsaved-work guards and error dialog buttons.

guard-replace-title = Edição em curso
guard-replace-headline-session = Não salvo: { $layer }
guard-replace-headline-one = 1 camada não salva
guard-replace-headline-many = { $count } camadas não salvas
guard-replace-detail =
    As mudanças serão perdidas.
    Abrir uma cena fecha a sessão e descarta o não salvo.
guard-replace-destructive = Descartar e abrir
guard-remove-headline = Não salvo: { $layer }
guard-remove-detail =
    As mudanças serão perdidas.
    Remover a camada descarta o não salvo.
guard-remove-destructive = Descartar e remover
guard-save = Salvar…
guard-cancel = Cancelar

error-retry-graphics = Tentar de novo
error-close = Fechar
error-details = Detalhes do erro
error-copy-details = Copiar detalhes

about-website = Site
about-source = Código
about-licenses = Licenças de terceiros
about-license-kind = Licença Apache 2.0
about-graphics = Gráficos: { $adapter }

## Mesh-edit operations, undo/redo, sculpt, measure, cut ruler, scene menu.

edit-select-faces-first = Selecione faces da malha primeiro
edit-no-changes = Sem mudanças: { $layer }
edit-apply-failed-title = Não deu para editar a seleção
edit-apply-failed-summary = Não deu para editar a seleção: { $detail }
edit-selected-faces = { $faces ->
    [one] { $faces } face selecionada
   *[other] { $faces } faces selecionadas
}
edit-selected-faces-across = { $faces ->
    [one] { $faces } face selecionada em { $layers } camadas
   *[other] { $faces } faces selecionadas em { $layers } camadas
}

holes-nothing = Nada para fechar: { $layer }
holes-partial = { $segments }, nada fechado: { $layer }
holes-closed = { $filled ->
    [one] Fechado { $filled } buraco
   *[other] Fechados { $filled } buracos
}
holes-closed-detail = { $closed }: { $layer }
holes-closed-segments = { $closed } ({ $segments }): { $layer }
holes-seg-healed = { $n ->
    [one] Curada { $n } fissura
   *[other] Curadas { $n } fissuras
}
holes-seg-border = borda do escaneamento aberta
holes-seg-oversize-limit = { $n ->
    [one] { $n } buraco acima do limite de { $limit } mm
   *[other] { $n } buracos acima do limite de { $limit } mm
}
holes-seg-oversize = { $n ->
    [one] { $n } buraco grande demais
   *[other] { $n } buracos grandes demais
}
holes-seg-damaged = { $n ->
    [one] Pulada { $n } borda danificada
   *[other] Puladas { $n } bordas danificadas
}
holes-seg-partial = { $n ->
    [one] { $n } buraco só em parte dentro da seleção
   *[other] { $n } buracos só em parte dentro da seleção
}
batchedit-delete = Seleção excluída
batchedit-crop = Recorte na seleção
batchedit-cut = Seleção cortada para nova camada
batchedit-separate = Seleção separada
batchedit-invert = Normais invertidas
batch-close-holes = Buracos internos fechados
batch-delete = Seleção excluída
batch-crop = Recorte na seleção
batch-cut = Seleção cortada
batch-separate = Seleção separada
batch-edited = Seleção editada
batchedit-edited = Camada editada
edit-applied-status = { $action }: { $layer }
batchedit-status = { $label } em { $n ->
    [one] { $n } camada visível
   *[other] { $n } camadas visíveis
}

select-covers-all = A seleção já cobre a malha toda: { $layer }
select-covers-remove = A seleção cobre tudo — remova a camada: { $layer }
select-splits = A seleção divide em { $parts } partes — refine a seleção: { $layer }
select-texture-budget = Separar em { $parts } partes copiaria a textura acima do limite de memória — refine a seleção: { $layer }
select-faces-cannot = Não dá para selecionar faces: { $layer }

undo-nothing = Nada para desfazer
redo-nothing = Nada para refazer
undo-undid = Edição desfeita: { $layer }
undo-unavailable = Desfazer indisponível — a cena mudou: { $layer }
redo-redid = Edição refeita: { $layer }
redo-unavailable = Refazer indisponível — a cena mudou: { $layer }

sculpt-armed-addremove = Adicionar/Remover: arraste para depositar, Shift escava; Ctrl/⌘+Shift suaviza pequenos detalhes
sculpt-armed-smooth = Suavizar: arraste para relaxar, Shift reforça
sculpt-off = Escultura desativada
sculpt-applied-undo = Escultura aplicada (Ctrl+Z desfaz)
sculpt-applied-locked = Escultura aplicada (sem desfazer: snapshot grande demais)
sculpt-failed-title = Escultura falhou
sculpt-failed = Não dá para esculpir esta camada: { $detail }
sculpt-worker-stopped = Processo de escultura parado: { $detail }
sculpt-preparing = Preparando a escultura…
sculpt-nonuniform-scale = A escultura exige uma malha com escala uniforme
sculpt-failure-worker-panicked = Processo de escultura falhou: { $detail }
sculpt-failure-spawn = Não foi possível iniciar o processo de escultura: { $detail }
sculpt-failure-kernel-pool = Não foi possível criar o pool de kernels de escultura: { $detail }
sculpt-failure-missing-undo-baseline = O traço de escultura não tem base para desfazer
sculpt-failure-shadow-poisoned = O bloqueio de sombra de escultura foi corrompido
sculpt-failure-shadow-shape = A sombra da escultura não corresponde mais à malha ativa
sculpt-failure-invalid-vertex-index = O processo de escultura retornou um índice de vértice inválido
sculpt-failure-worker-state-poisoned = O estado do processo de escultura foi corrompido — reinicie a Escultura
sculpt-failure-vertex-count-changed = O resultado da escultura mudou o número de vértices
sculpt-failure-topology-rebuild = Falha ao reconstruir a topologia da escultura: { $detail }
sculpt-worker-unavailable = Escultura indisponível
sculpt-input-overflow = Traçado de escultura cancelado: mudanças rápidas demais no pincel. Repita o traçado.
sculpt-finishing = Terminando o traço…
sculpt-finishing-history = Terminando a escultura antes da alteração no histórico…
sculpt-lasso-armed = Laço armado: clique ou arraste contorna; Enter, duplo-clique ou clique no início fecha
sculpt-lasso-off = Laço desarmado
sculpt-object-on = Escolher objeto: clique num objeto para selecioná-lo inteiro
sculpt-object-off = Escolher objeto desativado
sculpt-selection-cleared = Seleção limpa
sculpt-through-on = Seleção através
sculpt-through-off = Seleção de superfície

## Session close-outs and layer shortcuts.

session-applied = Sessão aplicada
session-reverted = Sessão revertida
edit-session-busy = Termine ou cancele a sessão antes
layers-none-hidden = Sem camadas ocultas para trazer
layer-opaque-again = Opaca de novo: { $label }
layer-translucent = Translúcida: { $label } (Shift+clique do meio restaura)
layer-restored = Visível de novo: { $label }
layer-hidden = Oculta: { $label } (Shift+Ctrl+clique do meio restaura)
layer-unnamed = camada { $n }
layer-removed = Camada removida: { $label }
layer-face-selection = Seleção de faces: { $label }

measure-distance = Distância: { $len }
measure-perpendicular = Perpendicular: { $len }
measure-to-line = Até a linha: { $len }, ângulo { $angle }
measure-line-angle = Ponta sobre uma linha
measure-line-angle-free = Qualquer ângulo
measure-line-angle-right = 90°
measure-line-angle-hint = Como uma régua encontra a linha de medição de outra. Com qualquer ângulo, a ponta fica onde você clica na linha e o ângulo é mostrado; a 90° é o pé da perpendicular.
measure-line-angle-shift = alterna enquanto pressionado
measure-thickness = Espessura de parede: { $len }
measure-open-wall = Superfície aberta: sem parede oposta na normal
measure-open-no-opposite-wall = aberto: sem parede oposta
measure-cannot-probe = Aqui não se mede: geometria degenerada
measure-cleared = Medições limpas

cut-lines = Linhas
section-panel-title = Seção
cut-mesh = Malha
cut-dist = Dist
cut-dist-hint = Distância: clique em dois pontos
cut-thick = Espes
cut-thick-hint = Espessura: clique num ponto do contorno
cut-close-section = Fechar seção
cut-snap = Ímã
cut-snap-hint = Ímã: cliques grudam no contorno
cut-empty = Sem interseção
cut-footer-distance = Arrastar = deslocar · clique 2 pts = distância · direito limpa · roda = zoom
cut-footer-thickness = Arrastar = deslocar · clique contorno = espessura · direito limpa · roda = zoom

## Bridge split panel and align session close-outs.

bridge-panel-title = Dividir ponte
bridge-mode-place = Posicione o disco
bridge-mode-calculating = Calculando…
bridge-mode-ready = Pronto
bridge-mode-failed = Tentativa falha
bridge-kerf = Corte
bridge-disc-size = Tamanho do disco
bridge-cancel = Cancelar
bridge-apply = Dividir ponte
bridge-err-miss = O disco errou a ponte. Posicione no conector.
bridge-err-tangent = O disco só encosta. Atravesse o conector.
bridge-err-small = Diâmetro { $have } mm; aqui precisa { $need } mm.
bridge-err-limit = Este corte pede disco de { $need } mm, acima do limite de { $max } mm.
bridge-err-no-result = Tentativa com superfície preservada, sem resultado útil. Malha original intacta.
bridge-err-invalid-cut = Tentativa falha, corte não validável. Malha original intacta.
bridge-err-invalid-side = Tentativa falha, { $side } não validável. Malha original intacta.
bridge-err-gap = Tentativa falha, vão não preservado. Malha original intacta.
bridge-err-empty = A camada não tem malha para dividir.
bridge-err-invalid = Ajustes do disco inválidos. Reinicie e tente de novo.
bridge-err-unusable = Sem resultado útil. Malha original intacta.

align-session-canceled = Alinhamento cancelado — tudo de volta (Ctrl+Z traz)
align-session-closed = Alinhamento fechado
align-session-closed-running = Alinhamento fechado — um ajuste ainda estava em andamento e foi descartado, tudo exatamente como você viu por último
align-session-kept = Alinhamento mantido — exporte para gravar

recent-clear = Limpar recentes
jump-list-recent-scans = Escaneamentos recentes

scene-already-origin = Tudo já na posição original
scene-positions-reset = Posições redefinidas (Ctrl+Z desfaz)

## Settings panel, bridge split, render error, tint.

settings-header = Ajustes
settings-section-files = Arquivos e exportação
settings-remember-export = Lembrar pasta de exportação
settings-remember-export-hint = Mesma pasta após reiniciar
settings-section-scene = Visualização e navegação
settings-frame-on-open = Enquadrar ao abrir
settings-frame-on-open-hint = Voltar à vista inicial quando um arquivo substitui a cena
settings-double-click = Duplo-clique recentraliza
settings-double-click-hint = Duplo-clique recentraliza a câmera no ponto
settings-orbit = Velocidade orbital
settings-orbit-hint = Quão rápido orbita arrastando com o direito
settings-zoom = Velocidade de zoom
settings-zoom-hint = Quanto cada clique da roda aproxima
settings-scroll = Rolagem
settings-scroll-pan = Mover
settings-scroll-zoom = Zoom
settings-background = Fundo
settings-bg-gray = Cinza
settings-bg-white = Branco
settings-bg-dark = Escuro
settings-ghost = Fantasma do lado cortado
settings-ghost-hint = Na vista de corte, mostrar o lado removido como fantasma
settings-measurements = Medições
settings-section-appearance = Aparência
settings-theme = Tema
settings-theme-light = Claro
settings-theme-dark = Escuro
settings-scale = Escala da interface
settings-scale-hint = Escala tudo; 1,0 mantém o sistema
settings-section-mesh = Edição de malhas
settings-remember-brush = Lembrar pincel
settings-remember-brush-hint = Manter tamanho e força entre sessões
settings-section-updates = Atualizações
settings-check-auto = Verificar ao iniciar
settings-check-now = Verificar
settings-check-disabled-hint = Verificações desativadas pelo ambiente
settings-check-busy-hint = Já há verificação em curso
settings-update-disabled = Desativado pelo ambiente
settings-update-checking = Verificando…
settings-update-current = Em dia
settings-update-skipped = Versão pulada
settings-update-failed = Não deu para verificar
settings-save-error = Preferências não salvas. Tentando de novo…
settings-save-error-hint = Arquivo de preferências indisponível
settings-shortcuts = Atalhos de teclado
settings-shortcuts-hint = Referência de teclado e mouse (F1)
settings-about = Sobre o OccluView

bridge-busy = Termine ou cancele a divisão antes
bridge-active = Divisão já ativa
bridge-target-gone = Alvo perdido
bridge-needs-mesh = A divisão precisa de uma malha de triângulos visível
bridge-place-disc = Divisão: posicione o disco separador
bridge-canceled-scene = Divisão cancelada: cena fechada
bridge-canceled-camera = Divisão cancelada: sem câmera
bridge-canceled-changed = Divisão cancelada: a malha mudou
bridge-canceled = Divisão cancelada
bridge-calculating = Divisão: calculando…
bridge-unavailable = Divisão indisponível agora
bridge-preview-stale = Prévia expirada
bridge-not-applied = Divisão não aplicada
bridge-complete = Divisão completa
bridge-complete-surface = Divisão completa (superfície; bordas naturais intactas)
bridge-complete-locked = Divisão completa (sem desfazer: snapshot grande demais)

render-failed-title = Não deu para renderizar
render-failed-summary = O arquivo abriu, mas a vista não renderiza.
render-failed-status = Falha no render

tint-choose = Escolher matiz
tint-group-model = Modelo
tint-group-overlays = Sobreposições contrastantes
tint-color-stone-iv = Pedra IV
tint-color-baked = Assado
tint-color-plaster = Gesso
tint-color-sage = Sálvia
tint-color-wax = Cera
tint-color-glacier = Geleira
tint-color-coral = Coral
tint-color-mint = Menta
tint-color-lilac = Lilás
tint-color-amber = Âmbar
tint-color-cobalt = Cobalto
tint-color-tangerine = Tangerina
tint-color-violet = Violeta
tint-color-lime = Lima
tint-color-teal = Verde-petróleo
tint-color-magenta = Magenta
tint-color-crimson = Carmesim
tint-color-slate = Ardósia

## Status tail: brush, lasso, loading, GPU, align jobs.

brush-no-mesh = Clique num ponto de cada malha, depois pinte
lasso-dropped = Laço solto
lasso-needs-points = O laço precisa de 3 pontos
loading-scene = Carregando cena…
gpu-failed-status = O driver reportou um problema
gpu-retry-status = Tentando gráficos de novo — se o problema continuar, salve o trabalho e reinicie o OccluView
gpu-failed-title = Problema gráfico
gpu-failed-summary = O driver reportou um problema ao desenhar. A vista pode estar incompleta. Salve e reinicie se repetir.
align-job-align = Alinhando…
align-job-refine = Refinando…
align-job-measure = Medindo…
align-markings-dropped =
    Marcas soltas
    a superfície mudou desde que foram pintadas

## Align failures and status lines.

align-fail-no-surface-fixed =
    Fixo: sem superfície
    O escaneamento fixo não tem superfície útil
align-fail-no-surface-moving =
    Móvel: sem superfície
    O escaneamento móvel não tem superfície útil
align-fail-recolor =
    Mapa descartado
    Medição descartada antes de colorir
align-fail-unobservable =
    Mapa pouco confiável
    A superfície não permite um mapa de calor confiável
align-fail-unvalidated =
    Scans grandes demais
    O melhor ajuste não foi executado — os escaneamentos são grandes demais ou a verificação demorou demais
align-fail-incomplete =
    Ajuste incompleto
    O ajuste fino não terminou. Execute-o novamente.
align-reject-toofew =
    Faltam setas
    Coloque mais setas ou aproxime os escaneamentos
align-reject-toomany =
    Setas demais
    Use no máximo 128 pares de setas
align-reject-unpaired =
    Complete cada seta
    Complete os dois lados de cada seta
align-reject-degenerate-plain =
    Espalhe mais os pontos
    Distribua os pontos pela superfície
align-reject-unit =
    Unidades diferentes
    Os escaneamentos usam unidades diferentes
align-reject-apart =
    Scans muito distantes
    Revise as setas e aproxime os escaneamentos
align-reject-inconsistent =
    Setas divergentes
    As setas não concordam — verifique se cada uma liga o mesmo ponto nos dois escaneamentos
align-reject-nonfinite =
    Ponto inválido
    O ponto ou a superfície selecionados são inválidos
align-status-stepped = Passou pelo histórico
align-status-moving-hand = Movendo à mão

## Occlusal contacts: right-click a scan to read where it meets its antagonist.
layer-menu-contacts = Mostrar contatos
layer-menu-hide-contacts = Ocultar contatos

contact-title = Contatos oclusais
contact-close-hint = Fechar a leitura e retirar as marcas dos dois escaneamentos
contact-against = { $subject } contra { $antagonist }
contact-unknown-layer = um escaneamento que não está mais aberto

contact-mode-marks = Contatos
contact-mode-marks-hint = Onde as superfícies se encontram, colorido pela profundidade do contato — o resto fica limpo, como o papel articular deixa
contact-mode-approach = Aproximação
contact-mode-approach-hint = Quão perto o outro escaneamento está em toda parte, incluindo a profundidade do contato

contact-load-label = vermelho em
unit-um-suffix = µm
unit-mm-suffix = mm
unit-mm2-suffix = mm²
unit-inches-suffix = in
measure-not-available = n/d
sculpt-prepare-worker-stopped = O processo de preparação da escultura parou inesperadamente.
contact-load-hint = A profundidade em que esta escala atinge o vermelho. Movê-la recolore o mapa já medido, sem medir de novo.
contact-flatten = Uma cor por contato
contact-flatten-hint = Reduzir cada área de contato ao seu ponto mais profundo. Desligado mantém a distribuição da profundidade dentro de cada marca.
# Label above the list of layers a contact reading can be measured against.
contact-antagonist-pick = Medido contra
contact-antagonist-pick-hint = O escaneamento mais próximo é escolhido automaticamente. Escolha outra camada para medir contra ela.

contact-legend-deepest = { $mm } mm na oclusão

contact-stats-area = Área de contato
contact-stats-contacts = Contatos
contact-stats-deepest = Mais profundo

contact-readout-gap = folga
contact-readout-load = profundidade

contact-status-measuring = Medindo…
contact-status-measuring-hint = As duas superfícies estão sendo lidas uma contra a outra
contact-status-remeasuring = Medindo de novo…
contact-status-remeasuring-hint = Um escaneamento se moveu, então as distâncias mudaram. O mapa está sendo lido novamente.
contact-status-needs-second = Uma leitura de contatos precisa de um segundo escaneamento visível para medir
contact-status-needs-second-hint = Abra o escaneamento antagonista ou mostre-o de novo e inicie a leitura
contact-probe-none = Nenhum ponto de escaneamento sob o ponteiro; passe o ponteiro sobre um ponto de um dos escaneamentos e pressione P
contact-status-subject-unusable = O escaneamento desta leitura não pode ser medido agora
contact-status-subject-unusable-hint = Mostre-o de novo ou deixe-o como malha de triângulos, e a leitura continua
contact-status-antagonist-unusable = O escaneamento usado como referência não pode ser medido agora
contact-status-antagonist-unusable-hint = Mostre-o de novo ou deixe-o como malha de triângulos, e a leitura continua
contact-status-no-overlap = Os escaneamentos estão longe demais
contact-status-no-overlap-hint = Nada em nenhuma das superfícies ficou ao alcance da leitura. Verifique se estão em oclusão.
contact-status-no-surface = Um dos escaneamentos não tem superfície para medir
contact-status-worker-failed = A medição não foi concluída
contact-status-failed-hint = Leia novamente; se continuar falhando, o par talvez precise de reparo antes.
contact-retry = Ler novamente

contact-opened = Lendo contatos em { $label }
contact-closed = Leitura de contatos encerrada
help-section-contacts = Contatos oclusais
help-hintline-contacts = Clique com o botão direito em uma camada · Mostrar contatos · o controle «vermelho em» recolore · Esc fecha
help-hint-contacts-read-its-occlusal-contacts-against-the-scan-it-bites = Ler os contatos oclusais contra o escaneamento antagonista
help-hint-contacts-read-the-contact-depth-under-the-cursor = Ler a profundidade do contato sob o ponteiro, em qualquer das arcadas
help-hint-contacts-move-the-depth-the-ramp-calls-fully-loaded = Mover a profundidade em que a escala atinge o vermelho
help-hint-contacts-switch-between-marks-only-and-the-whole-approach = Alternar entre apenas marcas e toda a aproximação
help-hint-contacts-close-the-reading-and-take-the-marks-off-both-scans = Fechar a leitura e retirar as marcas dos dois escaneamentos
help-hint-contacts-pin-the-depth-at-the-pointer = Fixar ou soltar a profundidade de contato no ponto sob o ponteiro
contact-legend-gap = folga até { $mm } mm
contact-stats-balance = Área por lado
contact-stats-balance-hover = Área de contato dividida pela linha média: antes / depois da linha
layer-menu-contacts-unavailable = Uma leitura de contatos precisa de duas malhas de triângulos visíveis — mostre ou abra antes o escaneamento antagonista

contact-details = Detalhes
contact-details-hint = Os números e a regra de uma cor por contato
contact-details-close = Ocultar detalhes

load-units-ambiguous = Unidades não verificadas: o formato declara metros, mas os scanners costumam exportar milímetros — { $suggestion }
load-units-suggest-meters = o tamanho sugere metros, então está cerca de 1000x menor do que deveria
load-units-suggest-millimeters = o tamanho sugere números em milímetros, foi assim que foi lido
load-units-unclear = o tamanho não decide; confira com uma medida conhecida

shell-preview-open = Abrir no OccluView
shell-preview-fit-view = Ajustar visualização
shell-preview-wireframe = Wireframe

## Two-scene workspace and layer transfer.
workspace-scene-name = Cena { $number }
workspace-scenes = Cenas
workspace-scene-new = Criar uma nova cena
workspace-two-views = Duas vistas
workspace-fullscreen = Mostrar somente esta cena
workspace-divider = Largura das cenas
workspace-drop-title = Escolha uma cena
workspace-drop-description = Onde estes arquivos devem ser adicionados?
workspace-cancel = Cancelar
workspace-close = Fechar cena
workspace-close-title = Alterações não salvas
workspace-close-question = Salvar as alterações em { $scenes }?
workspace-close-detail =
    O não salvo será perdido.
    Aguarde a conclusão das edições pendentes antes de salvar. Descartar fecha sem salvar.
workspace-discard-close = Descartar e fechar
workspace-two-scene-limit = Este espaço de trabalho oferece suporte a duas cenas.
layers-row-drag-hint = Clique para focar; arraste para mover para outra cena
workspace-layer-move-new-scene = Mover camada para uma nova cena
workspace-layer-move-scene = Mover camada para { $scene }

help-workspace-switch = Alternar a cena ativa
help-workspace-drag = Mover uma camada para outra cena ou criar uma cena na borda esquerda ou direita
help-workspace-divider = Ajustar a largura das cenas; Home restaura larguras iguais

workspace-wait-edit = Primeiro conclua ou cancele a edição nas duas cenas.
workspace-wait-load = Aguarde o carregamento das cenas.
workspace-wait-gesture = Primeiro termine o gesto atual do mouse.
workspace-history-order = Primeiro desfaça as alterações posteriores na outra cena.
workspace-history-budget = Não há espaço suficiente no histórico para esta operação.
workspace-stale-target = A cena ou camada não está mais disponível.
workspace-close-dialog = Primeiro feche a caixa de diálogo aberta.
workspace-import-cancelled = As importações pendentes foram canceladas ao fechar a cena.

## Align fit outcome messages.
align-fit-outdated =
    Scans alterados
    Os escaneamentos mudaram durante a correspondência
    execute novamente
align-fit-unsure =
    O ajuste é incerto
    confira no mapa de calor
align-input-nonfinite =
    Entrada inválida
    Valor numérico inválido: { $field } na posição { $index }.

layer-units-unverified = Unidades não confirmadas
layer-units-use-mm = Confirmar milímetros (manter escala)
layer-units-use-meters = Confirmar metros (escala ×1000)
layer-units-confirmed = Unidades da camada confirmadas. Desfazer restaura a interpretação anterior.
measure-units-unverified = Unidades não confirmadas: confira a camada marcada antes de usar as medições.
layer-units-source-scope = Aplica-se a todas as partes desta origem nesta cena. As outras cenas mantêm suas próprias decisões de unidades.
load-units-multiple = As unidades de várias camadas não estão confirmadas. Confira o menu de cada camada marcada.
load-material-color-ignored = A cor do material do OBJ não é exibida; o escaneamento mantém as próprias cores

## Startup notices, transfer and export diagnostics.

startup-failure-heading = Falha na inicialização
startup-fatal-title = O OccluView não conseguiu iniciar
startup-fatal-heading = O OccluView não conseguiu continuar.
startup-fatal-report-saved = Um relatório de erro foi salvo em:
startup-fatal-report-none = Não foi possível gravar um relatório de erro.
startup-diagnostics-title = Diagnóstico de gráficos do OccluView
startup-diagnostics-saved = O diagnóstico de gráficos foi salvo como:
startup-diagnostics-none = Não foi possível gravar um relatório de diagnóstico.
startup-diagnostic-report-label = Relatório de diagnóstico:
startup-native-path-peer-unsupported = A cópia do OccluView em execução não pode aceitar caminhos de arquivo nativos. Feche-a e reabra a cópia atualizada.
startup-native-path-handoff-unconfirmed = O OccluView não confirmou a solicitação de arquivos nativos. Ela pode já estar na fila; verifique a cópia em execução antes de fechá-la e reabrir a cópia atualizada.
crash-report-title = Relatório de erro do OccluView
crash-report-version-label = versão
crash-report-thread-label = thread
crash-report-location-label = local
crash-report-non-string-payload = conteúdo de pânico não textual
crash-report-unknown-location = local desconhecido
crash-report-unnamed-thread = sem nome

load-error-open-failed = Falha ao abrir
load-error-add-failed = Falha ao adicionar
detail-files-label = Arquivos:
detail-error-label = Erro:
detail-layer-label = Camada:
detail-path-label = Caminho:
load-format-reader-failed = falha do leitor de formato
load-loader-start-failed-heading = Falha ao iniciar a thread do carregador
load-scene-start-failed-heading = Não foi possível iniciar a cena
load-loader-stopped = o carregador de cenas parou antes de retornar um resultado
edit-apply-failed-details-heading = Falha na edição da seleção multicamada
repair-edit-failed-details-heading = Falha na edição da camada

mesh-export-failed-details-heading = Falha ao exportar a camada
mesh-export-unsupported-format-none = formato de exportação não suportado; escolha um arquivo de saída terminado em .ply, .stl ou .obj
mesh-export-unsupported-format = formato de exportação não suportado .{ $extension }; use .ply, .stl ou .obj
mesh-export-invalid-action = a exportação de camada recebeu uma ação que não é de exportação
mesh-export-layer-unavailable = a camada { $index } não está mais disponível
mesh-export-identity-changed = a identidade da camada mudou antes da exportação
export-units-unconfirmed = as unidades de uma camada marcada não estão confirmadas, então o tamanho dela é desconhecido. Confirme milímetros ou metros no menu dessa camada e salve novamente
dialog-filter-stl-mesh = Malha STL
dialog-filter-ply-mesh = Malha PLY
dialog-filter-obj-mesh = Malha OBJ
export-scene-error-mixed = uma exportação de cena não pode combinar malhas triangulares e nuvens de pontos; exporte essas camadas separadamente
export-scene-error-too-many-vertices = a cena combinada tem vértices demais para uma única malha
export-scene-error-invalid = a cena combinada falhou na validação da malha
export-scene-failed-details-heading = Falha ao exportar a cena
export-layers-failed-summary = { $failed ->
    [one] Falha ao exportar { $failed } camada
   *[other] Falha ao exportar { $failed } camadas
}
export-layers-failed-details-heading = Falha na exportação em lote das camadas
export-too-many-collisions = colisões de nomes simultâneas demais na exportação

workspace-scene-fallback = Cena
workspace-scene-create-failed = Não foi possível criar uma cena: { $detail }
workspace-scene-separate-viewport = A nova cena precisa de uma viewport separada.
workspace-transfer-same-scene = Escolha outra cena para a camada.
workspace-transfer-viewport-in-use = Essa viewport já está em uso.
workspace-transfer-scene-id-in-use = Essa identidade de cena já está em uso.
workspace-transfer-commit-failed = Não foi possível confirmar o histórico de transferência ({ $detail }); reversão: { $rollback }
workspace-transfer-rollback-complete = concluída
workspace-transfer-empty = Escolha pelo menos uma camada para mover.
workspace-transfer-source-closed = A cena de origem não está mais aberta.
workspace-transfer-destination-closed = A cena de destino não está mais aberta.
workspace-transfer-self = Uma cena não pode receber a própria camada.
workspace-transfer-layer-changed-scenes = Uma camada mudou de cena antes de o histórico de transferência ser aplicado.
workspace-transfer-already-in-destination = Uma camada transferida já existe no destino.
workspace-transfer-source-layer-gone = A camada de origem desapareceu durante a transferência.
workspace-transfer-payload-missing-layer = A transferência perdeu uma camada selecionada.
workspace-transfer-layer-not-in-destination = Uma camada transferida não está mais no destino.
workspace-transfer-already-in-source = Uma camada transferida já existe na origem.
workspace-transfer-destination-layer-gone = A camada de destino desapareceu durante a reversão.
workspace-transfer-source-empty = A cena de origem não tem camadas para mover.
workspace-transfer-duplicate-layer = Uma camada foi selecionada mais de uma vez.
workspace-transfer-layer-missing = Uma das camadas selecionadas não está mais na cena de origem.
workspace-transfer-destination-contains-layer = O destino já contém uma das camadas selecionadas.
workspace-transfer-destination-metadata-missing = Os metadados do destino criado não estão disponíveis.
workspace-transfer-restore-failed = Não foi possível restaurar a cena de destino: { $detail }
workspace-transfer-history-changed = A entrada do histórico de transferência mudou durante a navegação.
workspace-transfer-rekey-failed = { $detail }; reversão: { $rollback }

render-failed-details-heading = Falha na renderização
gpu-failed-details-heading = erro wgpu não capturado

update-check-worker-stopped = O processo de verificação de atualizações parou inesperadamente.
update-download-worker-stopped = O processo de download da atualização parou inesperadamente.
update-no-download-dir = Nenhum diretório privado disponível para o download.
update-download-start-failed = Não foi possível iniciar o download da atualização: { $detail }
