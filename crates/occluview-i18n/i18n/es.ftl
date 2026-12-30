## OccluView Spanish catalog.
## Keys, attributes and variables must match en.ftl exactly.

app-window-title = OccluView 3D Viewer
align-panel-title = Alinear escaneos
meshedit-window-title = Edición de mallas

settings-language-label = Idioma
settings-language-auto = Idioma del sistema
settings-language-auto-current = Idioma del sistema — { $language }
settings-language-catalog-fallback = { $tag } no está disponible; se usa inglés.
settings-language-save-error = No se pudo guardar el idioma. Reintentando…

about-title = Acerca de OccluView
about-tagline = Visor de escaneos dentales
about-version = Versión { $version }

update-window-title = Actualización de OccluView
update-available-title = Actualización disponible
update-available-body = Versión { $version } disponible
update-current-version = Tienes la { $version }.
update-download = Descargar actualización
update-open-release = Abrir la página de la versión
update-later = Más tarde
update-skip = Omitir esta versión
update-skip-tooltip = No volver a ofrecer esta versión; se ofrecerá la siguiente
update-downloading = Descargando OccluView { $version }
update-ready-title = OccluView { $version } listo
update-ready-hint-windows =
    OccluView se cerrará.
    El instalador se verificó. OccluView se cerrará mientras Windows aplica la actualización.
update-ready-hint-other =
    Se abrirá el instalador.
    El paquete se verificó. Se abrirá el instalador del sistema — confirma allí.
update-install-close = Instalar y cerrar
update-save-first =
    Guarda los cambios primero.
    Guarda los cambios y termina la herramienta activa antes de instalar.
update-failed-title = Falló la actualización
update-dismiss = Descartar

error-open-title = No se puede abrir el archivo
error-add-title = No se puede añadir el archivo

## Help surface.

help-title = Controles de teclado y ratón
help-close = Cerrar
help-gesture-rmb-drag = Arrastrar con BRM
help-gesture-mmb-drag = Arrastrar con BCM
help-gesture-wheel-pinch = Rueda / pellizco
help-gesture-mmb-click = Clic BCM
help-gesture-mmb-scene-tab = BCM: pestaña de escena
help-gesture-open = Ctrl/Command+O
help-gesture-undo = Ctrl/Command+Z
help-gesture-redo = Ctrl/Command+Y / Ctrl/Command+Shift+Z
help-gesture-delete = Supr

help-basic-tools = Editar / Alinear / Vista de corte
help-basic-sculpt = Añadir/Quitar / Suavizar
help-basic-close-scene = Cerrar la escena desde su pestaña o título
workspace-middle-close-hint = Clic central para cerrar la escena
help-section-navigation = Navegación
help-section-tools = Herramientas
help-section-mesh-editing = Edición de mallas
help-section-sculpt = Esculpido
help-section-align-measure = Alineación y medición
help-section-cut-view = Vista de corte
help-section-layers-preview = Capas y vista previa del Explorador

help-hintline-navigation = Arrastrar con BRM orbita · BCM desplaza · rueda/pellizco amplía · clic BCM enfoca
help-hintline-navigation-macos-pan = Arrastrar con BRM orbita · BCM desplaza · scroll del trackpad desplaza · rueda/pellizco amplía · clic BCM enfoca
help-hintline-navigation-macos-zoom = Arrastrar con BRM orbita · BCM desplaza · scroll del trackpad acerca · rueda/pellizco amplía · clic BCM enfoca
help-hintline-mesh-editing = Clic IZM selecciona · Shift+clic desmarca · rectángulo · Ctrl+Z deshace
help-hintline-sculpt = IZM esculpe · Shift cambia modo · Shift+rueda tamaño · Ctrl+rueda fuerza
help-hintline-align = IZM coloca · Ctrl/Command+arrastrar rota · Shift+arrastrar borra · BRM deshace
help-hintline-cut = IZM planta o mueve · Ctrl+rueda en Sección redimensiona · F invierte · Esc cierra
help-hintline-measure = IZM mide · BRM limpia · rueda zoom · Esc cierra

help-hint-navigation-orbit-the-camera = Orbitar la cámara
help-hint-navigation-pan-the-camera = Desplazar la cámara
help-hint-navigation-pan-the-camera-2 = Desplazar la cámara
help-hint-navigation-zoom-toward-the-pointer = Zoom hacia el puntero
help-hint-navigation-recenter-on-the-surface = Recentrar en la superficie
help-hint-navigation-recenter-on-the-surface-when-enabled = Recentrar en la superficie si está activado
help-hint-navigation-open-the-layer-or-scene-menu-when-stationary = Abrir el menú de capa o escena con clic quieto
help-hint-tools-open-a-file = Abrir un archivo
help-hint-tools-open-cut-view = Abrir vista de corte
help-hint-tools-arm-the-ruler = Activar la regla
help-hint-tools-arm-thickness = Activar grosor
help-hint-tools-open-align = Abrir alineación
help-hint-tools-open-mesh-editing = Abrir edición de mallas
help-hint-mesh-editing-select-a-face = Seleccionar una cara
help-hint-mesh-editing-unmark-a-face-or-screen-selection = Desmarcar una cara o la selección
help-hint-mesh-editing-select-faces-in-a-screen-rectangle = Seleccionar caras en un rectángulo
help-hint-mesh-editing-draw-a-freehand-selection-outline = Dibujar un contorno libre
help-hint-mesh-editing-close-and-apply-a-lasso-outline = Cerrar y aplicar el lazo
help-hint-mesh-editing-cancel-the-active-lasso-outline = Cancelar el lazo activo
help-hint-mesh-editing-select-all-visible-faces = Seleccionar todas las caras visibles
help-hint-mesh-editing-delete-selected-faces = Eliminar las caras seleccionadas
help-hint-mesh-editing-undo-the-last-mesh-edit = Deshacer la última edición
help-hint-mesh-editing-redo-the-last-mesh-edit = Rehacer la última edición
help-hint-sculpt-choose-add-remove = Elegir añadir/quitar
help-hint-sculpt-choose-smooth = Elegir suavizar
help-hint-sculpt-sculpt-under-the-brush = Esculpir bajo el pincel
help-hint-sculpt-remove-or-strengthen-the-active-brush-mode = Quitar o reforzar el modo activo
help-hint-sculpt-gentle-relax = Mantén Ctrl/⌘+Shift al arrastrar para suavizar los pequeños detalles de la superficie.
help-hint-sculpt-change-brush-size = Cambiar el tamaño del pincel
help-hint-sculpt-change-brush-intensity = Cambiar la fuerza del pincel
help-hint-align-measure-place-an-alignment-point-or-measurement-point = Colocar un punto de alineación o medición
help-hint-align-measure-end-a-ruler-on-a-ruler-line = Tras el primer punto, terminar la regla sobre una línea de medición; ese extremo se arrastra a lo largo de la línea
help-hint-align-measure-switch-between-any-angle-and-90 = Alternar entre cualquier ángulo y 90° respecto a la línea
help-hint-align-measure-rotate-a-scan-in-align-s-manual-mode = Rotar un escaneo en modo manual
help-hint-align-measure-erase-an-align-exclusion-region = Borrar una región de exclusión
help-hint-align-measure-change-align-exclusion-brush-size = Cambiar el tamaño del pincel de exclusión
help-hint-align-measure-undo-the-last-alignment-point-when-stationary = Deshacer el último punto con clic quieto
help-hint-align-measure-clear-measurements-when-stationary = Limpiar mediciones con clic quieto
help-hint-align-measure-close-the-active-measurement-tool = Cerrar la herramienta de medición
help-hint-cut-view-plant-or-move-the-cut-disc = Plantar o mover el disco de corte
help-hint-cut-view-change-disc-size = Cambiar el tamaño del disco
help-hint-cut-view-zoom-the-section-view = Zoom de la vista de sección
help-hint-cut-view-flip-the-kept-half-while-planted = Invertir la mitad conservada
help-hint-cut-view-unplant-the-disc-or-close-cut-view = Quitar el disco o cerrar la vista
help-hint-layers-preview-hide-the-layer-under-the-pointer = Ocultar la capa bajo el puntero
help-hint-layers-preview-restore-the-last-hidden-layer = Restaurar la última capa oculta
help-hint-layers-preview-toggle-layer-translucency = Alternar la translucidez
help-hint-layers-preview-orbit-the-preview-model = Orbitar el modelo
help-hint-layers-preview-zoom-the-preview-model = Zoom del modelo
help-hint-layers-preview-frame-the-preview-model = Encuadrar el modelo
help-hint-layers-preview-toggle-preview-wireframe = Alternar malla de alambre

## Toolbar, empty state.

toolbar-open-label = Abrir
toolbar-open-hint = Abrir archivos 3D ({ $shortcut })
dialog-filter-3d-files = Archivos 3D
toolbar-recent-hint = Archivos recientes
toolbar-add-label = Añadir
toolbar-add-hint = Añadir archivos a la escena actual
toolbar-cut-label = Vista de corte
toolbar-cut-hint = Cortar el modelo por un plano ({ $shortcut })
toolbar-cut-unavailable = La vista de corte necesita una capa visible
cut-blocked-by-edit = Termina la edición de mallas antes de abrir la vista de corte
toolbar-ruler-label = Regla
toolbar-ruler-hint = Medir una distancia: dos puntos en el modelo ({ $shortcut })
toolbar-thickness-label = Grosor
toolbar-thickness-hint = Sondear el grosor: un punto en la pared ({ $shortcut })
toolbar-measure-needs-layer = Medir necesita una capa de malla visible
toolbar-align-label = Alinear
toolbar-align-hint = Juntar dos escaneos: un punto en cada uno ({ $shortcut })
toolbar-edit-label = Editar
toolbar-edit-open = Edición de mallas abierta
toolbar-edit-hint = Edición de mallas: selección y esculpido ({ $shortcut })
toolbar-settings-label = Ajustes
toolbar-settings-hint = Abrir preferencias

empty-open-file = Abrir un archivo 3D
empty-formats-hint = STL · PLY · OBJ · GLB · OFF — o suelta archivos aquí

## Loading and export.

load-queued = { $count ->
    [one] { $count } capa en cola
   *[other] { $count } capas en cola
}
load-opening = { $count ->
    [one] Abriendo { $count } archivo…
   *[other] Abriendo { $count } archivos…
}
load-adding = { $count ->
    [one] Añadiendo { $count } archivo…
   *[other] Añadiendo { $count } archivos…
}
load-open-failed-start = Falló la apertura: no arranca el cargador
load-add-failed-start = Falló la adición: no arranca el cargador
load-loader-failed-summary = No se pudo iniciar el cargador de escena en segundo plano.
load-file-too-large = El archivo ocupa { $size } GiB, por encima de los { $limit } GiB que se leen de una vez
load-memory-budget-exceeded = La escena actual y estos archivos necesitan unos { $size } GiB; el límite de importación es { $limit } GiB. Cierra capas o carga menos archivos.
load-memory-needs-larger-computer = Abrirlo requiere unos { $size } GiB de memoria y en este equipo el visor puede usar { $limit } GiB. Un equipo con { $memory } GB de memoria o más puede abrirlo. O cierra capas y carga menos archivos.
load-action-failed-open = Falló la apertura: { $detail }
load-action-failed-add = Falló la adición: { $detail }
load-superseded-parked-open = Hay una apertura más reciente esperando: responde primero a su aviso

export-nothing-visible = Nada visible que guardar
export-unsupported-format = Formato de salida no soportado
export-scene-saved = Escena guardada: { $path }
export-scene-saved-unmerged = Escena guardada (texturas no fusionadas): { $path }
export-scene-failed-title = No se pudo guardar la escena
export-scene-failed-summary = No se pudo guardar la escena: { $detail }
export-layers-saved = { $written ->
    [one] Guardada { $written } capa en { $dir }
   *[other] Guardadas { $written } capas en { $dir }
}
export-layers-saved-failed = { $written ->
    [one] Guardada { $written } capa en { $dir }
   *[other] Guardadas { $written } capas en { $dir }
}; { $failed ->
    [one] { $failed } no se pudo escribir
   *[other] { $failed } no se pudieron escribir
}
export-layers-saved-renamed = { $written ->
    [one] Guardada { $written } capa en { $dir }
   *[other] Guardadas { $written } capas en { $dir }
}; { $renamed ->
    [one] { $renamed } archivo renombrado para conservar lo existente
   *[other] { $renamed } archivos renombrados para conservar lo existente
}
export-layers-saved-failed-renamed = { $written ->
    [one] Guardada { $written } capa en { $dir }
   *[other] Guardadas { $written } capas en { $dir }
}; { $failed ->
    [one] { $failed } no se pudo escribir
   *[other] { $failed } no se pudieron escribir
}; { $renamed ->
    [one] { $renamed } archivo renombrado para conservar lo existente
   *[other] { $renamed } archivos renombrados para conservar lo existente
}
mesh-exported-aligned = { $name } exportado en su posición alineada como { $format }: { $path }
mesh-exported-aligned-warnings = { $name } exportado en su posición alineada como { $format } (avisos: { $warnings }): { $path }
mesh-exported-unmoved = { $name } exportado (sin mover) como { $format }: { $path }
mesh-exported-unmoved-warnings = { $name } exportado (sin mover) como { $format } (avisos: { $warnings }): { $path }
mesh-warning-vertex-colors = colores de vértice no incluidos
mesh-warning-uvs = UV no incluidos
mesh-warning-texture-image = imagen de textura no incluida
mesh-warning-vertex-alpha = el alfa de vértice no se escribió
mesh-export-warnings = Advertencias de exportación: { $warnings }
mesh-export-failed-title = No se pudo exportar la capa
mesh-export-failed-summary = No se pudo exportar la capa: { $detail }

## Repair card and toasts.

repair-title = Reparación de mallas
repair-clean-headline = Nada que reparar — malla limpia
repair-line-welded = { $count ->
    [one] Soldado { $grouped } vértice duplicado
   *[other] Soldados { $grouped } vértices duplicados
}
repair-line-slivers = { $count ->
    [one] Eliminada { $grouped } cara degenerada
   *[other] Eliminadas { $grouped } caras degeneradas
}
repair-line-duplicate-faces = { $count ->
    [one] Eliminada { $grouped } cara duplicada
   *[other] Eliminadas { $grouped } caras duplicadas
}
repair-line-nonmanifold = { $count ->
    [one] Arreglada { $grouped } arista no manifold
   *[other] Arregladas { $grouped } aristas no manifold
}
repair-line-bowtie = { $count ->
    [one] Dividido { $grouped } vértice bowtie
   *[other] Divididos { $grouped } vértices bowtie
}
repair-line-reoriented = { $count ->
    [one] Reorientado { $grouped } triángulo
   *[other] Reorientados { $grouped } triángulos
}
repair-line-flipped = { $count ->
    [one] Volteada { $grouped } parte invertida
   *[other] Volteadas { $grouped } partes invertidas
}
repair-line-debris = { $count ->
    [one] Eliminada { $grouped } parte residual
   *[other] Eliminadas { $grouped } partes residuales
}
repair-line-pinholes = { $count ->
    [one] Cerrado { $grouped } poro
   *[other] Cerrados { $grouped } poros
}
repair-line-unused = { $count ->
    [one] Eliminado { $grouped } vértice sin uso
   *[other] Eliminados { $grouped } vértices sin uso
}
repair-open-rims = { $count ->
    [one] { $grouped } borde abierto (límite del escaneo)
   *[other] { $grouped } bordes abiertos (límite del escaneo)
}
repair-skipped-rims = { $count ->
    [one] { $grouped } borde sin rellenar (no simple)
   *[other] { $grouped } bordes sin rellenar (no simples)
}
repair-copy-title = Informe de reparación — { $layer }
repair-copy-before = Antes: { $vertices } vértices, { $triangles } triángulos
repair-copy-after = Después: { $vertices } vértices, { $triangles } triángulos
repair-copy-welded = Vértices duplicados soldados
repair-copy-slivers = Caras degeneradas eliminadas
repair-copy-duplicate-faces = Caras duplicadas eliminadas
repair-copy-nonmanifold = Aristas no manifold arregladas
repair-copy-bowtie = Vértices bowtie divididos
repair-copy-reoriented = Triángulos reorientados
repair-copy-flipped = Partes invertidas volteadas
repair-copy-debris = Partes residuales eliminadas
repair-copy-debris-faces = Caras residuales eliminadas
repair-copy-pinholes = Poros cerrados
repair-copy-unused = Vértices sin uso eliminados
repair-copy-open-rims = Bordes abiertos restantes (límite del escaneo)
repair-copy-skipped-rims = Bordes omitidos (no simples)
repair-toast-welded = { $count ->
    [one] soldado { $count } vértice
   *[other] soldados { $count } vértices
}
repair-toast-slivers = { $count ->
    [one] eliminada { $count } cara degenerada
   *[other] eliminadas { $count } caras degeneradas
}
repair-toast-duplicate-faces = { $count ->
    [one] { $count } cara duplicada
   *[other] { $count } caras duplicadas
}
repair-toast-nonmanifold = { $count ->
    [one] arreglada { $count } arista no manifold
   *[other] arregladas { $count } aristas no manifold
}
repair-toast-bowtie = { $count ->
    [one] dividido { $count } bowtie
   *[other] divididos { $count } bowties
}
repair-toast-reoriented = { $count ->
    [one] reorientado { $count } triángulo
   *[other] reorientados { $count } triángulos
}
repair-toast-flipped = { $count ->
    [one] volteada { $count } parte invertida
   *[other] volteadas { $count } partes invertidas
}
repair-toast-debris = { $count ->
    [one] eliminada { $count } parte residual
   *[other] eliminadas { $count } partes residuales
}
repair-toast-pinholes = { $count ->
    [one] cerrado { $count } poro
   *[other] cerrados { $count } poros
}
repair-toast-unused = { $count ->
    [one] eliminado { $count } vértice sin uso
   *[other] eliminados { $count } vértices sin uso
}
repair-toast-skipped = { $count ->
    [one] { $count } borde omitido (no simple)
   *[other] { $count } bordes omitidos (no simples)
}
repair-toast-done = Reparado { $layer }: { $parts }
repair-toast-clean-rims = Malla ya limpia: { $layer }, { $count ->
    [one] { $count } borde abierto
   *[other] { $count } bordes abiertos
}
repair-toast-clean = Malla ya limpia: { $layer }
repair-edit-busy = Edición de capa en curso
repair-units-unconfirmed = Las unidades de { $layer } no están confirmadas, así que su tamaño se desconoce. Confirma milímetros o metros en el menú de esta capa y repara de nuevo
repair-edit-failed-title = No se pudo editar la capa
repair-edit-failed-summary = No se pudo editar la capa: { $detail }
edit-locked-status = { $status } (sin deshacer: instantánea demasiado grande)

## Layers overlay, layer menu, scene menu.

layers-title = Capas
layers-count = { $count ->
    [one] { $count } capa
   *[other] { $count } capas
}
layers-row-hide = Ocultar capa
layers-row-show = Mostrar capa
layers-row-opacity = Opacidad de capa
layers-row-remove = Eliminar capa

layer-menu-next-tint = Siguiente tinte
layer-menu-hide-colors = Ocultar colores del escaneo
layer-menu-show-colors = Mostrar colores del escaneo
layer-menu-disable-texture = Desactivar textura
layer-menu-show-texture = Mostrar textura
layer-menu-mesh-editing = Edición de mallas
layer-menu-split-bridge = Dividir puente…
layer-menu-repair = Reparación de mallas
layer-menu-flip-normals = Invertir normales
layer-menu-export = Exportar capa…
layer-menu-hide-wireframe = Ocultar malla de alambre
layer-menu-show-wireframe = Malla de alambre superpuesta
layer-menu-remove = Eliminar capa

scene-menu-title = Escena
scene-menu-save = Guardar escena como…
scene-menu-save-each = Guardar cada capa…
scene-menu-reset = Restablecer posiciones
scene-menu-fit = Encuadrar vista

## Mesh editor palette.

meshedit-tab-edit = Edición de mallas
meshedit-tab-sculpt = Esculpido
meshedit-cancel-session = Cancelar la sesión (se revierten las ediciones)
meshedit-section-selection = Selección
meshedit-section-edit-selection = Editar selección
meshedit-section-close-holes = Cerrar agujeros
meshedit-section-sculpt = Esculpido
meshedit-cell-lasso = Lazo
meshedit-cell-lasso-hint = Contorno libre: clic coloca puntos, doble clic cierra · Shift desmarca
meshedit-cell-object = Objeto
meshedit-cell-object-hint = Clic en un objeto entero de un STL multipartes · Shift desmarca
meshedit-cell-surface = Superficie
meshedit-cell-surface-hint = Marcar solo la superficie frontal visible
meshedit-cell-through = A través
meshedit-cell-through-hint = Marcar a través de la malla, incluidos reversos ocultos
meshedit-cell-all = Todo
meshedit-cell-all-hint = Marcar todas las caras (Ctrl+A)
meshedit-cell-none = Nada
meshedit-cell-none-hint = Limpiar la marca
meshedit-cell-invert = Invertir
meshedit-cell-invert-hint = Intercambiar marcadas y sin marcar
meshedit-cell-delete = Eliminar
meshedit-cell-delete-hint = Eliminar las caras marcadas
meshedit-cell-crop = Recortar
meshedit-cell-crop-hint = Conservar solo el área marcada, quitar el resto
meshedit-cell-cut = Cortar
meshedit-cell-cut-hint = Mover las caras marcadas a una malla nueva — la original queda
meshedit-cell-separate = Separar
meshedit-cell-separate-hint = Dividir la región en una malla por parte conexa
meshedit-cell-close-holes = Cerrar agujeros
meshedit-cell-close-holes-hint = Cerrar agujeros solo con las caras vecinas marcadas. Los bordes quedan abiertos.
meshedit-sculpt-addremove = Añadir / Quitar
meshedit-sculpt-addremove-hint = Aportar material arrastrando; Shift excava. Ctrl/⌘+Shift suaviza pequeños detalles de la superficie. Shift+rueda redimensiona, Ctrl+rueda cambia fuerza. Tecla: 1.
meshedit-sculpt-smooth = Suavizar
meshedit-sculpt-smooth-hint = Alisa la superficie arrastrando; Shift refuerza el alisado. Shift+rueda cambia el tamaño, Ctrl+rueda la fuerza. Tecla: 2.
meshedit-section-sculpt-tip = Punta
meshedit-sculpt-tip-ball = Bola
meshedit-sculpt-tip-ball-hint = Huella redonda: máxima en el centro y se desvanece hacia el borde.
meshedit-sculpt-tip-knife = Cuchilla
meshedit-sculpt-tip-knife-hint = Filo estrecho que se ensancha en dirección transversal al trazo.
meshedit-sculpt-tip-cylinder = Cilindro
meshedit-sculpt-tip-cylinder-hint = Huella plana con borde suave para nivelar una cara.

meshedit-slider-size = Tamaño
meshedit-slider-size-hint = Tamaño del pincel (Shift + rueda)
meshedit-slider-force = Fuerza
meshedit-slider-force-hint = Fuerza del pincel (Ctrl + rueda)
meshedit-limit-value = Perímetro máximo
meshedit-limit-label = límite
meshedit-limit-checkbox-hint = Limitar la reparación a bordes con perímetro hasta este valor
meshedit-limit-drag-hint = Desactivado cierra todo agujero seguro del área; el borde queda abierto
meshedit-status-unsaved = Ediciones sin guardar
meshedit-status-unsaved-hint = Sin confirmar: Aceptar aplica, Cancelar revierte
meshedit-status-hint-sculpt = Arrastra sobre la superficie para esculpir · BRM orbita
meshedit-status-hint-object = Clic en un objeto para elegirlo entero · Shift desmarca
meshedit-status-hint-lasso = Clic perfila · doble clic cierra · Shift desmarca
meshedit-status-hint-default = Arrastra un cuadro para marcar · Shift desmarca · Supr borra
meshedit-session-undo = Deshacer
meshedit-session-undo-hint = Deshacer la última edición (Ctrl+Z)
meshedit-session-redo = Rehacer
meshedit-session-redo-hint = Rehacer la edición deshecha (Ctrl+Y)
meshedit-session-cancel = Cancelar
meshedit-session-cancel-hint = Descartar todas las ediciones de la sesión
meshedit-session-done = Aceptar
meshedit-session-done-hint = Aplicar las ediciones y cerrar el editor

## Align Scans window.

align-tab-auto = Auto
align-tab-manual = Manual
align-constraint-free = Libre
align-constraint-free-hint = Arrastra el escaneo en cualquier dirección
align-constraint-z = Vertical
align-constraint-z-hint = Arrastrar solo en vertical
align-constraint-xy = Plano
align-constraint-xy-hint = Arrastrar solo en horizontal
align-manual-drag-hint = Arrastra un escaneo para moverlo · Ctrl+arrastrar lo gira sobre su centro siguiendo el cursor; en el borde lo hace rodar
align-undo = Deshacer
align-undo-hint = Un paso atrás
align-redo = Rehacer
align-redo-hint = Un paso adelante
align-prompt-moving = Clic en escaneo móvil
align-prompt-other = Mismo punto, otro escaneo
align-prompt-alternate = Marca puntos correspondientes
align-prompt-hint = Clic alternando puntos en las mismas posiciones de ambas mallas
align-prompt-drag = Arrastra un escaneo
align-prompt-more = Un par más
align-orient-any = Libre
align-orient-facing = Opuestas
align-orient-same = Iguales
align-prompt-placed = { $count ->
    [one] { $count } flecha colocada
   *[other] { $count } flechas colocadas
}
align-back = Atrás
align-back-hint = Deshacer una flecha — clic derecho hace lo mismo
align-clear = Limpiar
align-clear-hint = Soltar todas las flechas y elegir dos escaneos — quedan donde están
align-fit-perform = Alinear
align-fit-perform-hint = Mover la malla a las flechas — mínimo dos flechas
align-fit-refine = Ajuste fino
align-fit-refine-hint = Ajusta la pose aproximada actual sobre las superficies cercanas que coinciden. Coloca primero los puntos de forma aproximada, o salta ese paso si los escaneos ya están cerca. Revisa el resultado antes de aceptarlo
align-max-influence = Influencia máx.
align-max-influence-hint = Solo se mide en el mapa de desviación la superficie dentro de esta distancia del escaneo fijo. Un valor alto puede empeorar el resultado
align-orientation-match = La orientación debe coincidir
align-orientation-inverted = La orientación debe coincidir invertida
align-orientation-ignored = Se ignora la orientación
align-orientation-either-hint = Acepta ambos sentidos. El cálculo suele tardar más
align-exclude = Excluir
align-exclude-hint = Pintar la superficie que el ajuste debe ignorar
align-commit-cancel = Cancelar
align-commit-cancel-hint-moved = Devolver todo y cerrar — Ctrl+Z trae la alineación
align-commit-cancel-hint-clean = Cerrar sin cambiar nada
align-commit-done = Aceptar
align-commit-done-hint = Conservar la alineación y cerrar — exporta para guardar

## Deviation map.

align-map-heatmap = Mapa de calor
align-map-heatmap-hint = Colorear un escaneo por su distancia al otro
align-map-requires-refine = Ejecuta primero Ajuste fino
align-map-max = máx
align-map-min = mín
align-map-not-measured = no medido
align-map-not-measured-hint = Ninguna superficie del otro escaneo al alcance de estos vértices. Un diente o puente en un solo escaneo es lo normal, no un error — no hay nada que medir.

## Align roles, brush, mask commands, align status lines.

align-pair-decided = { $moving } → { $fixed }
align-pair-guessed = { $moving } → { $fixed } (supuesto)
align-pair-hint-decided = { $moving } se mueve, { $fixed } queda
align-pair-hint-guessed = Sin clics, supuesto por orden de apertura. Tu primer clic decide: { $moving } se mueve, { $fixed } queda
align-pair-swap = Intercambiar
align-pair-swap-hint = Ajustar al revés — las flechas van con él

align-brush-title = Pincel
align-brush-close = Cerrar el pincel — las marcas se conservan
align-brush-mesh-selection = Selección de malla
align-brush-moving = Móvil
align-brush-fixed = Fija
align-brush-both = Ambos
align-brush-both-hint = Pinta y aplica en ambos escaneos — la superficie bajo el cursor recibe el trazo
align-brush-size = Tamaño
align-brush-inverse = Borrar
align-brush-inverse-hint = Arrastrar borra en vez de marcar. Shift lo invierte
align-brush-auto-radius = Radio auto
align-brush-auto-radius-hint = Radio del área conservada en cada extremo de flecha
align-brush-size-status = Pincel { $size } mm
align-status-no-summary = No hay superficie comparable

align-mask-fit-everywhere = Todo
align-mask-fit-everywhere-hint = Limpiar todas las marcas
align-mask-fit-everywhere-report =
    Marcas limpias
    ajuste en todo el escaneo
align-mask-fit-everywhere-report-one = { $name }: marcas borradas
align-mask-fit-nowhere = Nada
align-mask-fit-nowhere-hint = Marcar toda la malla — el ajuste no tendrá efecto
align-mask-fit-nowhere-report =
    Malla entera marcada
    el ajuste no tendrá efecto
align-mask-fit-nowhere-report-one = { $name }: escaneo completo excluido del ajuste
align-mask-invert = Invertir
align-mask-invert-hint = Marcar lo sin marcar y viceversa
align-mask-invert-report = Marcas invertidas
align-mask-invert-report-one = { $name }: marcas invertidas
align-mask-automatic = Auto
align-mask-automatic-hint = Ajustar solo un área pequeña en cada extremo
align-mask-automatic-report = Ajuste solo en extremos de flecha
align-mask-automatic-report-one = { $name }: ajuste solo alrededor de las puntas de flecha
align-mask-automatic-empty =
    Coincidencia en todas partes
    la región cubrió todo el escaneo, así que no se excluyó nada

align-status-half-dropped = Flecha a medias descartada
align-status-turned = Par girado
align-status-cleared = Par limpiado
align-status-two-scans = Dos escaneos a la vista — clic en un punto de cada uno
align-status-no-surface =
    Sin superficie ahí
    Una nube de puntos no tiene superficie que emparejar
align-status-moved = Punto movido
align-status-wrong-scan =
    Tercer escaneo
    Ese escaneo no es del par — pulsa Limpiar y reintenta
align-status-one-scan = Uno de los escaneos
align-status-place-first =
    Primero marca ambos
    Coloca primero un punto en cada escaneo
align-status-scaled =
    Escaneo escalado
    Ese escaneo trae colocación escalada, no alineable
align-status-pose-refused =
    Escaneo no disponible
    El ajuste terminó, pero su escaneo ya no está
align-status-worker-unavailable =
    Alineación detenida
    El proceso de alineación se detuvo — reinicia la herramienta
align-fit-busy = Ya hay un ajuste en curso — la ventana se desbloquea cuando termine
align-status-measure-dropped =
    Medición descartada
    el pincel posee los colores
align-status-measure-unavailable =
    Medición no aplicada
    el escaneo cambió; ejecuta Ajuste fino de nuevo
align-status-map-elsewhere =
    Mapa de calor retirado
    Mapa de calor retirado: aquí la pose puede cambiar — ejecuta de nuevo Ajuste fino para recuperarlo

## Align result status lines.

align-status-measured = Mapa de calor actualizado
align-status-aligned-points = Alineado por puntos
align-status-aligned =
    Alineado por puntos
    ejecuta Ajuste fino para asentar las superficies.
align-status-refined = Ajuste fino listo
align-status-remeasure =
    { $reason }
    ejecuta Ajuste fino para medir de nuevo
align-status-settings-changed = Ajustes de coincidencia cambiados
align-status-visibility-changed = Cambió la visibilidad de un escaneo seleccionado
align-drag-moving = Moviendo { $name } a mano
align-drag-unrecorded =
    Fuera del historial
    Movido a mano, pero este paso no quedó en el historial — Ctrl+Z no lo deshará
align-drag-moved =
    { $name }: movimiento de { $moved } mm a mano
    (Ctrl+Z deshace)
align-status-moved-hand = Movido a mano
align-status-scan-changed = El escaneo cambió
align-status-hidden =
    Capa oculta
    { $name }. Muéstrala para alinear contra ella
align-status-markings-changed = Marcas cambiadas
align-status-place-arrow-first =
    Coloca una flecha
    Coloca al menos una flecha antes de marcar

## Unsaved-work guards and error dialog buttons.

guard-replace-title = Edición en curso
guard-replace-headline-session = Sin guardar: { $layer }
guard-replace-headline-one = 1 capa sin guardar
guard-replace-headline-many = { $count } capas sin guardar
guard-replace-detail =
    Los cambios se perderán.
    Abrir una escena cierra la sesión y descarta lo no guardado.
guard-replace-destructive = Descartar y abrir
guard-remove-headline = Sin guardar: { $layer }
guard-remove-detail =
    Sus cambios se perderán.
    Eliminar la capa descarta lo no guardado.
guard-remove-destructive = Descartar y eliminar
guard-save = Guardar…
guard-cancel = Cancelar

error-retry-graphics = Intentar de nuevo
error-close = Cerrar
error-details = Detalles del error
error-copy-details = Copiar detalles

about-website = Sitio web
about-source = Código
about-licenses = Licencias de terceros
about-license-kind = Apache License 2.0
about-graphics = Gráficos: { $adapter }

## Mesh-edit operations, undo/redo, sculpt, measure, cut ruler, scene menu.

edit-select-faces-first = Selecciona primero caras de la malla
edit-no-changes = Sin cambios: { $layer }
edit-apply-failed-title = No se pudo editar la selección
edit-apply-failed-summary = No se pudo editar la selección: { $detail }
edit-selected-faces = { $faces ->
    [one] { $faces } cara seleccionada
   *[other] { $faces } caras seleccionadas
}
edit-selected-faces-across = { $faces ->
    [one] { $faces } cara seleccionada en { $layers } capas
   *[other] { $faces } caras seleccionadas en { $layers } capas
}

holes-nothing = Nada que cerrar: { $layer }
holes-partial = { $segments }, sin cerrar: { $layer }
holes-closed = { $filled ->
    [one] Cerrado { $filled } agujero
   *[other] Cerrados { $filled } agujeros
}
holes-closed-detail = { $closed }: { $layer }
holes-closed-segments = { $closed } ({ $segments }): { $layer }
holes-seg-healed = { $n ->
    [one] Curada { $n } mella
   *[other] Curadas { $n } mellas
}
holes-seg-border = borde del escaneo abierto
holes-seg-oversize-limit = { $n ->
    [one] { $n } agujero sobre el límite de { $limit } mm
   *[other] { $n } agujeros sobre el límite de { $limit } mm
}
holes-seg-oversize = { $n ->
    [one] { $n } agujero demasiado grande
   *[other] { $n } agujeros demasiado grandes
}
holes-seg-damaged = { $n ->
    [one] Omitido { $n } borde dañado
   *[other] Omitidos { $n } bordes dañados
}
holes-seg-partial = { $n ->
    [one] { $n } agujero solo en parte dentro de la selección
   *[other] { $n } agujeros solo en parte dentro de la selección
}
batchedit-delete = Selección eliminada
batchedit-crop = Recorte a la selección
batchedit-cut = Selección cortada a una nueva capa
batchedit-separate = Selección separada
batchedit-invert = Normales invertidas
batch-close-holes = Agujeros interiores cerrados
batch-delete = Selección eliminada
batch-crop = Recorte a la selección
batch-cut = Selección cortada
batch-separate = Selección separada
batch-edited = Selección editada
batchedit-edited = Capa editada
edit-applied-status = { $action }: { $layer }
batchedit-status = { $label } en { $n ->
    [one] { $n } capa visible
   *[other] { $n } capas visibles
}

select-covers-all = La selección ya cubre toda la malla: { $layer }
select-covers-remove = La selección cubre todo — mejor elimina la capa: { $layer }
select-splits = La selección se parte en { $parts } — afina la selección: { $layer }
select-texture-budget = Separar en { $parts } partes copiaría la textura por encima del límite de memoria — afina la selección: { $layer }
select-faces-cannot = No se pueden elegir caras: { $layer }

undo-nothing = Nada que deshacer
redo-nothing = Nada que rehacer
undo-undid = Edición deshecha: { $layer }
undo-unavailable = Deshacer no disponible — la escena cambió: { $layer }
redo-redid = Edición rehecha: { $layer }
redo-unavailable = Rehacer no disponible — la escena cambió: { $layer }

sculpt-armed-addremove = Añadir/Quitar: arrastra para aportar, Shift excava; Ctrl/⌘+Shift suaviza pequeños detalles
sculpt-armed-smooth = Suavizar: arrastra para relajar, Shift refuerza
sculpt-off = Esculpido desactivado
sculpt-applied-undo = Esculpido aplicado (Ctrl+Z deshace)
sculpt-applied-locked = Esculpido aplicado (sin deshacer: instantánea demasiado grande)
sculpt-failed-title = Esculpido fallido
sculpt-failed = No se puede esculpir esta capa: { $detail }
sculpt-worker-stopped = Proceso de esculpido detenido: { $detail }
sculpt-preparing = Preparando el esculpido…
sculpt-nonuniform-scale = El esculpido requiere una malla con escala uniforme
sculpt-failure-worker-panicked = El proceso de esculpido falló: { $detail }
sculpt-failure-spawn = No se pudo iniciar el proceso de esculpido: { $detail }
sculpt-failure-kernel-pool = No se pudo crear el grupo de núcleos de esculpido: { $detail }
sculpt-failure-missing-undo-baseline = El trazo de esculpido no tiene base para deshacer
sculpt-failure-shadow-poisoned = El bloqueo de sombra de esculpido se corrompió
sculpt-failure-shadow-shape = La sombra del esculpido ya no coincide con la malla activa
sculpt-failure-invalid-vertex-index = El proceso de esculpido devolvió un índice de vértice no válido
sculpt-failure-worker-state-poisoned = El estado del proceso de esculpido se corrompió — reinicia Esculpido
sculpt-failure-vertex-count-changed = El resultado de esculpido cambió el número de vértices
sculpt-failure-topology-rebuild = No se pudo reconstruir la topología del esculpido: { $detail }
sculpt-worker-unavailable = Esculpido no disponible
sculpt-input-overflow = Trazo de esculpido cancelado: demasiados cambios rápidos del pincel. Repite el trazo.
sculpt-finishing = Terminando trazo…
sculpt-finishing-history = Terminando esculpido antes del historial…
sculpt-lasso-armed = Lazo armado: clic o arrastre perfila; Enter, doble clic o clic en el punto inicial cierra
sculpt-lasso-off = Lazo desarmado
sculpt-object-on = Elegir objeto: clic para elegirlo entero
sculpt-object-off = Elegir objeto desactivado
sculpt-selection-cleared = Selección limpiada
sculpt-through-on = Selección a través
sculpt-through-off = Selección de superficie

## Session close-outs and layer shortcuts.

session-applied = Sesión aplicada
session-reverted = Sesión revertida
edit-session-busy = Termina o cancela la sesión primero
layers-none-hidden = Sin capas ocultas que traer
layer-opaque-again = Opaca de nuevo: { $label }
layer-translucent = Translúcida: { $label } (Shift+clic medio restaura)
layer-restored = Visible de nuevo: { $label }
layer-hidden = Oculta: { $label } (Shift+Ctrl+clic medio restaura)
layer-unnamed = capa { $n }
layer-removed = Capa eliminada: { $label }
layer-face-selection = Selección de caras: { $label }

measure-distance = Distancia: { $len }
measure-perpendicular = Perpendicular: { $len }
measure-to-line = Hasta la línea: { $len }, ángulo { $angle }
measure-line-angle = Extremo sobre una línea
measure-line-angle-free = Cualquier ángulo
measure-line-angle-right = 90°
measure-line-angle-hint = Cómo una regla se encuentra con la línea de medición de otra. Con cualquier ángulo, el extremo queda donde hace clic en la línea y se muestra el ángulo; a 90° es el pie de la perpendicular.
measure-line-angle-shift = cambia mientras se mantiene
measure-thickness = Grosor de pared: { $len }
measure-open-wall = Superficie abierta: sin pared opuesta en la normal
measure-open-no-opposite-wall = abierto: sin pared opuesta
measure-cannot-probe = Aquí no se puede medir: geometría degenerada
measure-cleared = Mediciones limpiadas

cut-lines = Líneas
section-panel-title = Sección
cut-mesh = Malla
cut-dist = Dist
cut-dist-hint = Distancia: clic en dos puntos
cut-thick = Grosor
cut-thick-hint = Grosor: clic en un punto del contorno
cut-close-section = Cerrar sección
cut-snap = Imán
cut-snap-hint = Imán: los clics se pegan al contorno
cut-empty = Sin intersección
cut-footer-distance = Arrastrar = desplazar · clic 2 ptos = distancia · clic derecho limpia · rueda = zoom
cut-footer-thickness = Arrastrar = desplazar · clic contorno = grosor · clic derecho limpia · rueda = zoom

## Bridge split panel and align session close-outs.

bridge-panel-title = Dividir puente
bridge-mode-place = Coloca el disco
bridge-mode-calculating = Calculando…
bridge-mode-ready = Listo
bridge-mode-failed = Intento fallido
bridge-kerf = Corte
bridge-disc-size = Tamaño del disco
bridge-cancel = Cancelar
bridge-apply = Dividir puente
bridge-err-miss = El disco no toca el puente. Mételo en el conector.
bridge-err-tangent = El disco solo roza. Atraviesa el conector.
bridge-err-small = Diámetro { $have } mm; aquí hacen falta { $need } mm.
bridge-err-limit = Este corte pide disco de { $need } mm, sobre el límite de { $max } mm.
bridge-err-no-result = Intento con superficie preservada, sin resultado útil. Malla original intacta.
bridge-err-invalid-cut = Intento fallido, el corte no valida. Malla original intacta.
bridge-err-invalid-side = Intento fallido, { $side } no valida. Malla original intacta.
bridge-err-gap = Intento fallido, el hueco no se conserva. Malla original intacta.
bridge-err-empty = La capa no tiene malla de triángulos que dividir.
bridge-err-invalid = Ajustes de disco inválidos. Reinicia y reintenta.
bridge-err-unusable = Sin resultado útil. Malla original intacta.

align-session-canceled = Alineación cancelada — todo vuelve atrás (Ctrl+Z la trae)
align-session-closed = Alineación cerrada
align-session-closed-running = Alineación cerrada — un ajuste corría y se soltó, todo como lo veías
align-session-kept = Alineación guardada — exporta el escaneo para escribirla

recent-clear = Limpiar recientes
jump-list-recent-scans = Escaneos recientes

scene-already-origin = Todo ya en su posición original
scene-positions-reset = Posiciones restablecidas (Ctrl+Z deshace)

## Settings panel, bridge split, render error, tint.

settings-header = Ajustes
settings-section-files = Archivos y exportación
settings-remember-export = Recordar carpeta de exportación
settings-remember-export-hint = Misma carpeta tras reiniciar OccluView
settings-section-scene = Vista y navegación
settings-frame-on-open = Encuadrar al abrir
settings-frame-on-open-hint = Volver a la vista inicial cuando un archivo reemplaza la escena
settings-double-click = Doble clic reencuadra
settings-double-click-hint = Doble clic recentra la cámara en el punto
settings-orbit = Velocidad orbital
settings-orbit-hint = Cómo de rápido orbita arrastrando con el derecho
settings-zoom = Velocidad de zoom
settings-zoom-hint = Cuánto acerca cada muesca de rueda
settings-scroll = Desplazamiento
settings-scroll-pan = Desplazar
settings-scroll-zoom = Zoom
settings-background = Fondo
settings-bg-gray = Gris
settings-bg-white = Blanco
settings-bg-dark = Oscuro
settings-ghost = Fantasma del lado cortado
settings-ghost-hint = En corte, mostrar el lado quitado como fantasma
settings-measurements = Mediciones
settings-section-appearance = Apariencia
settings-theme = Tema
settings-theme-light = Claro
settings-theme-dark = Oscuro
settings-scale = Escala de interfaz
settings-scale-hint = Escala todo; 1,0 mantiene el sistema
settings-section-mesh = Edición de mallas
settings-remember-brush = Recordar pincel
settings-remember-brush-hint = Conservar tamaño y fuerza entre sesiones
settings-section-updates = Actualizaciones
settings-check-auto = Comprobar al iniciar
settings-check-now = Comprobar
settings-check-disabled-hint = El entorno desactiva las comprobaciones
settings-check-busy-hint = Ya hay una comprobación en curso
settings-update-disabled = Desactivado por el entorno
settings-update-checking = Comprobando…
settings-update-current = Al día
settings-update-skipped = Versión omitida
settings-update-failed = No se pudo comprobar
settings-save-error = No se pudieron guardar los ajustes. Reintentando…
settings-save-error-hint = El archivo de ajustes no está disponible
settings-shortcuts = Atajos de teclado
settings-shortcuts-hint = Referencia de teclado y ratón (F1)
settings-about = Acerca de OccluView

bridge-busy = Termina o cancela la división primero
bridge-active = División ya activa
bridge-target-gone = Objetivo perdido
bridge-needs-mesh = La división necesita malla triangular visible
bridge-place-disc = División: coloca el disco separador
bridge-canceled-scene = División cancelada: escena cerrada
bridge-canceled-camera = División cancelada: sin cámara
bridge-canceled-changed = División cancelada: la malla cambió
bridge-canceled = División cancelada
bridge-calculating = División: calculando…
bridge-unavailable = División no disponible ahora
bridge-preview-stale = Vista previa caducada
bridge-not-applied = División no aplicada
bridge-complete = División completa
bridge-complete-surface = División completa (superficie; bordes naturales intactos)
bridge-complete-locked = División completa (sin deshacer: instantánea demasiado grande)

render-failed-title = No se pudo renderizar
render-failed-summary = El archivo se abrió, pero la vista no se pudo renderizar.
render-failed-status = Falló el render

tint-choose = Elegir tinte
tint-group-model = Modelo
tint-group-overlays = Superposiciones de contraste
tint-color-stone-iv = Piedra IV
tint-color-baked = Cocido
tint-color-plaster = Yeso
tint-color-sage = Salvia
tint-color-wax = Cera
tint-color-glacier = Glaciar
tint-color-coral = Coral
tint-color-mint = Menta
tint-color-lilac = Lila
tint-color-amber = Ámbar
tint-color-cobalt = Cobalto
tint-color-tangerine = Mandarina
tint-color-violet = Violeta
tint-color-lime = Lima
tint-color-teal = Verde azulado
tint-color-magenta = Magenta
tint-color-crimson = Carmesí
tint-color-slate = Pizarra

## Status tail: brush, lasso, loading, GPU, align jobs.

brush-no-mesh = Clic en un punto de cada malla, luego pinta
lasso-dropped = Lazo soltado
lasso-needs-points = El lazo necesita 3 puntos mínimo
loading-scene = Cargando escena…
gpu-failed-status = El driver reportó un problema
gpu-retry-status = Reintentando gráficos: si el problema persiste, guarda tu trabajo y reinicia OccluView
gpu-failed-title = Problema de gráficos
gpu-failed-summary = El driver reportó un problema al dibujar. La vista puede estar incompleta. Guarda y reinicia si se repite.
align-job-align = Alineando…
align-job-refine = Refinando…
align-job-measure = Midiendo…
align-markings-dropped =
    Marcas soltadas
    la superficie cambió tras pintar

## Worker-built align failures.

align-fail-no-surface-fixed =
    Fija: sin superficie
    El escaneo fijo no tiene superficie útil
align-fail-no-surface-moving =
    Móvil: sin superficie
    El escaneo móvil no tiene superficie útil
align-fail-recolor =
    Mapa descartado
    Medición descartada antes de colorear
align-fail-unobservable =
    Mapa poco fiable
    La superficie no permite un mapa de calor fiable
align-fail-unvalidated =
    Escaneos demasiado grandes
    El mejor ajuste no se ejecutó: los escaneos son demasiado grandes o la comprobación tardó demasiado
align-fail-incomplete =
    Ajuste incompleto
    El ajuste no terminó. Vuelve a ejecutarlo.
align-reject-toofew =
    Faltan flechas
    Coloca más flechas o acerca los escaneos
align-reject-toomany =
    Demasiadas flechas
    Usa como máximo 128 pares de flechas
align-reject-unpaired =
    Completa cada flecha
    Completa ambos lados de cada flecha
align-reject-degenerate-plain =
    Separa más los puntos
    Distribuye los puntos por la superficie
align-reject-unit =
    Unidades distintas
    Los escaneos usan unidades distintas
align-reject-apart =
    Escaneos demasiado separados
    Revisa las flechas y acerca los escaneos
align-reject-inconsistent =
    Las flechas discrepan
    Las flechas no concuerdan: revisa que cada flecha una el mismo punto en ambos escaneos
align-reject-nonfinite =
    Punto no válido
    El punto o la superficie seleccionados no son válidos
align-status-stepped = Pasos por el historial
align-status-moving-hand = Moviendo a mano

## Occlusal contacts: right-click a scan to read where it meets its antagonist.
layer-menu-contacts = Mostrar contactos
layer-menu-hide-contacts = Ocultar contactos

contact-title = Contactos oclusales
contact-close-hint = Cerrar la lectura y quitar las marcas de ambos escaneos
contact-against = { $subject } contra { $antagonist }
contact-unknown-layer = un escaneo que ya no está abierto

contact-mode-marks = Contactos
contact-mode-marks-hint = Donde las superficies se encuentran, coloreado por profundidad de contacto — el resto queda limpio, como lo deja el papel de articulación
contact-mode-approach = Aproximación
contact-mode-approach-hint = Cuán cerca está el otro escaneo en todas partes, incluida la profundidad de contacto

contact-load-label = rojo en
unit-um-suffix = µm
unit-mm-suffix = mm
unit-mm2-suffix = mm²
unit-inches-suffix = in
measure-not-available = n/d
sculpt-prepare-worker-stopped = El proceso de preparación de esculpido se detuvo inesperadamente.
contact-load-hint = La profundidad a la que esta escala alcanza el rojo. Moverla recolorea el mapa ya medido, sin volver a medir.
contact-flatten = Un color por contacto
contact-flatten-hint = Reducir cada zona de contacto a su punto más profundo. Desactivado conserva la distribución de profundidad dentro de cada marca.
# Label above the list of layers a contact reading can be measured against.
contact-antagonist-pick = Medido contra
contact-antagonist-pick-hint = El escaneo más cercano se elige automáticamente. Elige otra capa para medir contra ella.

contact-legend-deepest = { $mm } mm dentro de la mordida

contact-stats-area = Área de contacto
contact-stats-contacts = Contactos
contact-stats-deepest = Más profundo

contact-readout-gap = holgura
contact-readout-load = profundidad

contact-status-measuring = Midiendo…
contact-status-measuring-hint = Se están leyendo las dos superficies entre sí
contact-status-remeasuring = Volviendo a medir…
contact-status-remeasuring-hint = Un escaneo se movió, así que las distancias cambiaron. El mapa se lee de nuevo.
contact-status-needs-second = Una lectura de contactos necesita un segundo escaneo visible contra el que medir
contact-status-needs-second-hint = Abre el escaneo antagonista o muéstralo de nuevo y empieza la lectura
contact-probe-none = No hay ningún punto de escaneo bajo el puntero; sitúa el puntero sobre un punto de cualquiera de los escaneos y pulsa P
contact-status-subject-unusable = El escaneo del que trata esta lectura no se puede medir ahora mismo
contact-status-subject-unusable-hint = Muéstralo de nuevo o déjalo como malla de triángulos, y la lectura continúa
contact-status-antagonist-unusable = El escaneo contra el que se mide no se puede medir ahora mismo
contact-status-antagonist-unusable-hint = Muéstralo de nuevo o déjalo como malla de triángulos, y la lectura continúa
contact-status-no-overlap = Los escaneos están demasiado separados
contact-status-no-overlap-hint = Nada de ninguna de las dos superficies quedó al alcance de la lectura. Comprueba que estén en oclusión.
contact-status-no-surface = Uno de los dos escaneos no tiene superficie que medir
contact-status-worker-failed = La medición no se completó
contact-status-failed-hint = Lee de nuevo; si sigue fallando, puede que el par necesite reparación primero.
contact-retry = Leer de nuevo

contact-opened = Leyendo contactos en { $label }
contact-closed = Lectura de contactos cerrada
help-section-contacts = Contactos oclusales
help-hintline-contacts = Clic derecho en una capa · Mostrar contactos · mueve «rojo en» para recolorear · Esc cierra
help-hint-contacts-read-its-occlusal-contacts-against-the-scan-it-bites = Leer sus contactos oclusales contra el escaneo antagonista
help-hint-contacts-read-the-contact-depth-under-the-cursor = Leer la profundidad del contacto bajo el puntero, en cualquiera de las arcadas
help-hint-contacts-move-the-depth-the-ramp-calls-fully-loaded = Mover la profundidad a la que la escala alcanza el rojo
help-hint-contacts-switch-between-marks-only-and-the-whole-approach = Cambiar entre solo marcas y toda la aproximación
help-hint-contacts-close-the-reading-and-take-the-marks-off-both-scans = Cerrar la lectura y quitar las marcas de ambos escaneos
help-hint-contacts-pin-the-depth-at-the-pointer = Fijar o soltar la profundidad de contacto en el punto bajo el puntero
contact-legend-gap = holgura hasta { $mm } mm
contact-stats-balance = Área por lado
contact-stats-balance-hover = Área de contacto dividida por la línea media: antes / después de la línea
layer-menu-contacts-unavailable = Una lectura de contactos necesita dos mallas de triángulos visibles: muestra o abre antes el escaneo antagonista

contact-details = Detalles
contact-details-hint = Los números y la regla de un color por contacto
contact-details-close = Ocultar detalles

load-units-ambiguous = Unidades sin verificar: el formato declara metros, pero los escáneres suelen exportar milímetros — { $suggestion }
load-units-suggest-meters = el tamaño sugiere metros, así que es unas 1000 veces más pequeño de lo que debería
load-units-suggest-millimeters = el tamaño sugiere números en milímetros, así se leyó
load-units-unclear = el tamaño no lo decide; compruébalo con una medida conocida

shell-preview-open = Abrir en OccluView
shell-preview-fit-view = Ajustar vista
shell-preview-wireframe = Malla de alambre

## Two-scene workspace and layer transfer.
workspace-scene-name = Escena { $number }
workspace-scenes = Escenas
workspace-scene-new = Crear una escena nueva
workspace-two-views = Dos vistas
workspace-fullscreen = Mostrar solo esta escena
workspace-divider = Ancho de las escenas
workspace-drop-title = Elegir una escena
workspace-drop-description = ¿Dónde se deben añadir estos archivos?
workspace-cancel = Cancelar
workspace-close = Cerrar escena
workspace-close-title = Cambios sin guardar
workspace-close-question = ¿Guardar los cambios de { $scenes }?
workspace-close-detail =
    Lo no guardado se perderá.
    Espera a que terminen las ediciones pendientes antes de guardar. Si descartas los cambios, se cerrará sin guardar.
workspace-discard-close = Descartar y cerrar
workspace-two-scene-limit = Este espacio de trabajo admite dos escenas.
layers-row-drag-hint = Haz clic para activar la capa; arrástrala a otra escena para moverla
workspace-layer-move-new-scene = Mover la capa a una escena nueva
workspace-layer-move-scene = Mover la capa a { $scene }

help-workspace-switch = Cambiar la escena activa
help-workspace-drag = Mover una capa a otra escena o crear una escena en el borde izquierdo o derecho
help-workspace-divider = Ajustar el ancho de las escenas; Inicio restaura anchos iguales

workspace-wait-edit = Primero termina o cancela la edición en ambas escenas.
workspace-wait-load = Espera a que terminen de cargar las escenas.
workspace-wait-gesture = Primero termina el gesto actual del ratón.
workspace-history-order = Primero deshaz los cambios posteriores en la otra escena.
workspace-history-budget = No hay suficiente espacio en el historial para esta operación.
workspace-stale-target = La escena o capa ya no está disponible.
workspace-close-dialog = Primero cierra el diálogo abierto.
workspace-import-cancelled = Las importaciones pendientes se cancelaron al cerrar su escena.

## Align fit outcome messages.
align-fit-outdated =
    Escaneos modificados
    Los escaneos cambiaron durante la comparación
    repítela
align-fit-unsure =
    El ajuste es incierto
    revísalo en el mapa de calor
align-input-nonfinite =
    Entrada no válida
    Valor numérico inválido: { $field } en la posición { $index }.

layer-units-unverified = Unidades sin confirmar
layer-units-use-mm = Confirmar milímetros (mantener escala)
layer-units-use-meters = Confirmar metros (escala ×1000)
layer-units-confirmed = Unidades de la capa confirmadas. Deshacer restaura la interpretación anterior.
measure-units-unverified = Unidades sin confirmar: revisa la capa marcada antes de utilizar las mediciones.
layer-units-source-scope = Se aplica a todas las piezas de esta fuente en esta escena. Las otras escenas conservan sus propias decisiones de unidades.
load-units-multiple = Las unidades de varias capas no están confirmadas. Revisa el menú de cada capa marcada.
load-material-color-ignored = El color de material del OBJ no se muestra; el escaneo conserva sus propios colores

## Startup notices, transfer and export diagnostics.

startup-failure-heading = Error de inicio
startup-fatal-title = OccluView no pudo iniciarse
startup-fatal-heading = OccluView no pudo continuar.
startup-fatal-report-saved = Se guardó un informe de fallo en:
startup-fatal-report-none = No se pudo escribir ningún informe de fallo.
startup-diagnostics-title = Diagnóstico de gráficos de OccluView
startup-diagnostics-saved = El diagnóstico de gráficos se guardó como:
startup-diagnostics-none = No se pudo escribir ningún informe de diagnóstico.
startup-diagnostic-report-label = Informe de diagnóstico:
startup-native-path-peer-unsupported = La copia de OccluView en ejecución no puede aceptar rutas de archivo nativas. Ciérrala y vuelve a abrir la copia actualizada.
startup-native-path-handoff-unconfirmed = OccluView no confirmó la solicitud nativa de archivos. Puede estar ya en cola; comprueba la copia en ejecución antes de cerrarla y volver a abrir la copia actualizada.
crash-report-title = Informe de fallo de OccluView
crash-report-version-label = versión
crash-report-thread-label = hilo
crash-report-location-label = ubicación
crash-report-non-string-payload = carga de pánico sin texto
crash-report-unknown-location = ubicación desconocida
crash-report-unnamed-thread = sin nombre

load-error-open-failed = Error al abrir
load-error-add-failed = Error al añadir
detail-files-label = Archivos:
detail-error-label = Error:
detail-layer-label = Capa:
detail-path-label = Ruta:
load-format-reader-failed = el lector de formato falló
load-loader-start-failed-heading = No se pudo iniciar el hilo del cargador
load-scene-start-failed-heading = No se pudo iniciar la escena
load-loader-stopped = el cargador de escenas se detuvo antes de devolver un resultado
edit-apply-failed-details-heading = Falló la edición de selección multicapa
repair-edit-failed-details-heading = Falló la edición de la capa

mesh-export-failed-details-heading = Falló la exportación de la capa
mesh-export-unsupported-format-none = formato de exportación no compatible; elige un archivo de salida con extensión .ply, .stl u .obj
mesh-export-unsupported-format = formato de exportación no compatible .{ $extension }; usa .ply, .stl u .obj
mesh-export-invalid-action = la exportación de capa recibió una acción que no es de exportación
mesh-export-layer-unavailable = la capa { $index } ya no está disponible
mesh-export-identity-changed = la identidad de la capa cambió antes de exportar
export-units-unconfirmed = las unidades de una capa marcada no están confirmadas, así que su tamaño se desconoce. Confirma milímetros o metros en el menú de esa capa y guarda de nuevo
dialog-filter-stl-mesh = Malla STL
dialog-filter-ply-mesh = Malla PLY
dialog-filter-obj-mesh = Malla OBJ
export-scene-error-mixed = una exportación de escena no puede combinar mallas triangulares y nubes de puntos; exporta esas capas por separado
export-scene-error-too-many-vertices = la escena combinada tiene demasiados vértices para una sola malla
export-scene-error-invalid = la escena combinada no superó la validación de malla
export-scene-failed-details-heading = Falló la exportación de la escena
export-layers-failed-summary = { $failed ->
    [one] { $failed } exportación de capa falló
   *[other] { $failed } exportaciones de capa fallaron
}
export-layers-failed-details-heading = Falló la exportación por lotes de capas
export-too-many-collisions = demasiadas colisiones de nombres simultáneas al exportar

workspace-scene-fallback = Escena
workspace-scene-create-failed = No se pudo crear una escena: { $detail }
workspace-scene-separate-viewport = La escena nueva necesita un viewport separado.
workspace-transfer-same-scene = Elige otra escena para la capa.
workspace-transfer-viewport-in-use = Ese viewport ya está en uso.
workspace-transfer-scene-id-in-use = Esa identidad de escena ya está en uso.
workspace-transfer-commit-failed = No se pudo confirmar el historial de transferencia ({ $detail }); reversión: { $rollback }
workspace-transfer-rollback-complete = completada
workspace-transfer-empty = Elige al menos una capa para mover.
workspace-transfer-source-closed = La escena de origen ya no está abierta.
workspace-transfer-destination-closed = La escena de destino ya no está abierta.
workspace-transfer-self = Una escena no puede recibir su propia capa.
workspace-transfer-layer-changed-scenes = Una capa cambió de escena antes de aplicar el historial de transferencia.
workspace-transfer-already-in-destination = Una capa transferida ya existe en el destino.
workspace-transfer-source-layer-gone = La capa de origen desapareció durante la transferencia.
workspace-transfer-payload-missing-layer = La transferencia perdió una capa seleccionada.
workspace-transfer-layer-not-in-destination = Una capa transferida ya no está en el destino.
workspace-transfer-already-in-source = Una capa transferida ya existe en el origen.
workspace-transfer-destination-layer-gone = La capa de destino desapareció durante la reversión.
workspace-transfer-source-empty = La escena de origen no tiene capas para mover.
workspace-transfer-duplicate-layer = Una capa se seleccionó más de una vez.
workspace-transfer-layer-missing = Una de las capas seleccionadas ya no está en la escena de origen.
workspace-transfer-destination-contains-layer = El destino ya contiene una de las capas seleccionadas.
workspace-transfer-destination-metadata-missing = Los metadatos del destino creado no están disponibles.
workspace-transfer-restore-failed = No se pudo restaurar la escena de destino: { $detail }
workspace-transfer-history-changed = La entrada del historial de transferencia cambió durante la navegación.
workspace-transfer-rekey-failed = { $detail }; reversión: { $rollback }

render-failed-details-heading = Falló la representación
gpu-failed-details-heading = error wgpu no capturado

update-check-worker-stopped = El proceso de comprobación de actualizaciones se detuvo inesperadamente.
update-download-worker-stopped = El proceso de descarga de actualizaciones se detuvo inesperadamente.
update-no-download-dir = No hay un directorio privado disponible para la descarga.
update-download-start-failed = No se pudo iniciar la descarga de la actualización: { $detail }
