## OccluView Russian catalog.
## Keys, attributes and variables must match en.ftl.
## Plural selects use the Russian categories: one, few, many, other.

app-window-title = OccluView 3D Viewer
align-panel-title = Сопоставление сканов
meshedit-window-title = Редактирование сетки

settings-language-label = Язык
settings-language-auto = Язык системы
settings-language-auto-current = Язык системы — { $language }
settings-language-catalog-fallback = { $tag } недоступен; используется английский.
settings-language-save-error = Не удалось сохранить язык. Повторная попытка…

about-title = Об OccluView
about-tagline = Просмотр стоматологических сканов
about-version = Версия { $version }

update-window-title = Обновление OccluView
update-available-title = Доступно обновление
update-available-body = Доступна версия { $version }
update-current-version = Установлена версия { $version }.
update-download = Загрузить обновление
update-open-release = Открыть страницу релиза
update-later = Позже
update-skip = Пропустить эту версию
update-skip-tooltip = Больше не предлагать эту версию; следующий релиз будет предложен
update-downloading = Загрузка OccluView { $version }
update-ready-title = OccluView { $version } готов
update-ready-hint-windows =
    OccluView закроется для обновления.
    Установщик проверен. OccluView закроется, пока Windows применяет обновление.
update-ready-hint-other =
    Откроется системный установщик.
    Пакет проверен. Откроется системный установщик — подтвердите обновление там.
update-install-close = Установить и закрыть
update-save-first =
    Сначала сохраните правки.
    Сохраните изменения и завершите работу инструмента перед установкой.
update-failed-title = Обновление не удалось
update-dismiss = Скрыть

error-open-title = Не удаётся открыть файл
error-add-title = Не удаётся добавить файл

## Help surface. Key names in this catalog stay invariant; mouse-button abbreviations follow the language.

help-title = Управление с клавиатуры и мыши
help-close = Закрыть
help-gesture-rmb-drag = ПКМ перетаскивание
help-gesture-mmb-drag = СКМ перетаскивание
help-gesture-wheel-pinch = Колесо / сведение
help-gesture-mmb-click = Клик СКМ
help-gesture-mmb-scene-tab = СКМ: вкладка сцены
help-gesture-open = Ctrl/Command+O
help-gesture-undo = Ctrl/Command+Z
help-gesture-redo = Ctrl/Command+Y / Ctrl/Command+Shift+Z
help-gesture-delete = Del

help-basic-tools = Правка / Сопоставление / Сечение
help-basic-sculpt = Добавить/Удалить / Сгладить
help-basic-close-scene = Закрыть сцену по вкладке или заголовку
workspace-middle-close-hint = Средняя кнопка — закрыть сцену
help-section-navigation = Навигация
help-section-tools = Инструменты
help-section-mesh-editing = Редактирование сетки
help-section-sculpt = Скульптинг
help-section-align-measure = Сопоставление и измерения
help-section-cut-view = Сечение
help-section-layers-preview = Слои и предпросмотр в проводнике

help-hintline-navigation = ПКМ вращение · СКМ панорама · колесо/сведение масштаб · СКМ фокус
help-hintline-navigation-macos-pan = ПКМ вращение · СКМ панорама · прокрутка трекпада перемещает · колесо/сведение масштаб · СКМ фокус
help-hintline-navigation-macos-zoom = ПКМ вращение · СКМ панорама · прокрутка трекпада масштабирует · колесо/сведение масштаб · СКМ фокус
help-hintline-mesh-editing = ЛКМ выбор · Shift+клик снять · рамка · Ctrl+Z отмена
help-hintline-sculpt = ЛКМ скульптинг · Shift меняет режим · Shift+колесо размер · Ctrl+колесо сила
help-hintline-align = ЛКМ точка · Ctrl/Command+перетаскивание поворот · Shift+перетаскивание стереть · ПКМ отмена
help-hintline-cut = ЛКМ установить/сдвинуть · Ctrl+колесо в сечении меняет размер · F переворот · Esc закрыть
help-hintline-measure = ЛКМ измерить · ПКМ очистить · колесо масштаб · Esc закрыть

help-hint-navigation-orbit-the-camera = Вращение камеры
help-hint-navigation-pan-the-camera = Панорама камеры
help-hint-navigation-pan-the-camera-2 = Панорама камеры
help-hint-navigation-zoom-toward-the-pointer = Масштаб к указателю
help-hint-navigation-recenter-on-the-surface = Центрировать на поверхности
help-hint-navigation-recenter-on-the-surface-when-enabled = Центрировать на поверхности, если включено
help-hint-navigation-open-the-layer-or-scene-menu-when-stationary = Открыть меню слоя или сцены неподвижным кликом
help-hint-tools-open-a-file = Открыть файл
help-hint-tools-open-cut-view = Открыть сечение
help-hint-tools-arm-the-ruler = Включить линейку
help-hint-tools-arm-thickness = Включить толщину
help-hint-tools-open-align = Открыть сопоставление
help-hint-tools-open-mesh-editing = Открыть редактирование сетки
help-hint-mesh-editing-select-a-face = Выбрать грань
help-hint-mesh-editing-unmark-a-face-or-screen-selection = Снять пометку с грани или экранного выбора
help-hint-mesh-editing-select-faces-in-a-screen-rectangle = Выбрать грани в экранном прямоугольнике
help-hint-mesh-editing-draw-a-freehand-selection-outline = Нарисовать произвольный контур выбора
help-hint-mesh-editing-close-and-apply-a-lasso-outline = Замкнуть и применить контур лассо
help-hint-mesh-editing-cancel-the-active-lasso-outline = Отменить активное лассо
help-hint-mesh-editing-select-all-visible-faces = Выбрать все видимые грани
help-hint-mesh-editing-delete-selected-faces = Удалить выбранные грани
help-hint-mesh-editing-undo-the-last-mesh-edit = Отменить последнее изменение сетки
help-hint-mesh-editing-redo-the-last-mesh-edit = Вернуть последнее изменение сетки
help-hint-sculpt-choose-add-remove = Выбрать добавление/удаление
help-hint-sculpt-choose-smooth = Выбрать сглаживание
help-hint-sculpt-sculpt-under-the-brush = Скульптинг под кистью
help-hint-sculpt-remove-or-strengthen-the-active-brush-mode = Удалить или усилить активный режим кисти
help-hint-sculpt-gentle-relax = Ctrl/⌘+Shift при перетаскивании мягко выравнивает мелкие неровности поверхности.
help-hint-sculpt-change-brush-size = Изменить размер кисти
help-hint-sculpt-change-brush-intensity = Изменить силу кисти
help-hint-align-measure-place-an-alignment-point-or-measurement-point = Поставить точку сопоставления или измерения
help-hint-align-measure-end-a-ruler-on-a-ruler-line = После первой точки закончить линейку на линии другой линейки; этот конец можно тянуть вдоль линии
help-hint-align-measure-switch-between-any-angle-and-90 = Переключить: любой угол или 90° к линии
help-hint-align-measure-rotate-a-scan-in-align-s-manual-mode = Повернуть скан в ручном режиме сопоставления
help-hint-align-measure-erase-an-align-exclusion-region = Стереть исключённую область сопоставления
help-hint-align-measure-change-align-exclusion-brush-size = Изменить размер кисти исключения
help-hint-align-measure-undo-the-last-alignment-point-when-stationary = Отменить последнюю точку неподвижным кликом
help-hint-align-measure-clear-measurements-when-stationary = Очистить измерения неподвижным кликом
help-hint-align-measure-close-the-active-measurement-tool = Закрыть активный инструмент измерения
help-hint-cut-view-plant-or-move-the-cut-disc = Установить или сдвинуть секущий диск
help-hint-cut-view-change-disc-size = Изменить размер диска
help-hint-cut-view-zoom-the-section-view = Масштаб вида сечения
help-hint-cut-view-flip-the-kept-half-while-planted = Отразить оставляемую половину
help-hint-cut-view-unplant-the-disc-or-close-cut-view = Снять диск или закрыть сечение
help-hint-layers-preview-hide-the-layer-under-the-pointer = Скрыть слой под указателем
help-hint-layers-preview-restore-the-last-hidden-layer = Вернуть последний скрытый слой
help-hint-layers-preview-toggle-layer-translucency = Переключить полупрозрачность слоя
help-hint-layers-preview-orbit-the-preview-model = Вращение модели предпросмотра
help-hint-layers-preview-zoom-the-preview-model = Масштаб модели предпросмотра
help-hint-layers-preview-frame-the-preview-model = Вписать модель предпросмотра
help-hint-layers-preview-toggle-preview-wireframe = Переключить каркас предпросмотра

## Toolbar, empty state.

toolbar-open-label = Открыть
toolbar-open-hint = Открыть 3D-файлы ({ $shortcut })
dialog-filter-3d-files = 3D-файлы
toolbar-recent-hint = Недавние файлы
toolbar-add-label = Добавить
toolbar-add-hint = Добавить файлы в текущую сцену
toolbar-cut-label = Сечение
toolbar-cut-hint = Рассечь модель плоскостью ({ $shortcut })
toolbar-cut-unavailable = Для сечения нужен видимый слой
cut-blocked-by-edit = Сначала завершите редактирование сетки, потом откройте сечение
toolbar-ruler-label = Линейка
toolbar-ruler-hint = Измерить расстояние: две точки на модели ({ $shortcut })
toolbar-thickness-label = Толщина
toolbar-thickness-hint = Измерить толщину стенки: точка на оболочке ({ $shortcut })
toolbar-measure-needs-layer = Для измерения нужен видимый слой сетки
toolbar-align-label = Сопоставление
toolbar-align-hint = Совместить два скана: по точке на каждом ({ $shortcut })
toolbar-edit-label = Правка
toolbar-edit-open = Редактирование сетки открыто
toolbar-edit-hint = Редактирование сетки: выбор и скульптинг ({ $shortcut })
toolbar-settings-label = Настройки
toolbar-settings-hint = Открыть настройки

empty-open-file = Открыть 3D-файл
empty-formats-hint = STL · PLY · OBJ · GLB · OFF — или перетащите файлы сюда

## Loading and export.

load-queued = { $count ->
    [one] В очереди { $count } слой
    [few] В очереди { $count } слоя
    [many] В очереди { $count } слоёв
   *[other] В очереди { $count } слоёв
}
load-opening = { $count ->
    [one] Открытие { $count } файла…
    [few] Открытие { $count } файлов…
    [many] Открытие { $count } файлов…
   *[other] Открытие { $count } файлов…
}
load-adding = { $count ->
    [one] Добавление { $count } файла…
    [few] Добавление { $count } файлов…
    [many] Добавление { $count } файлов…
   *[other] Добавление { $count } файлов…
}
load-open-failed-start = Не удалось открыть: загрузчик не запустился
load-add-failed-start = Не удалось добавить: загрузчик не запустился
load-loader-failed-summary = Не удалось запустить фоновый загрузчик сцены.
load-file-too-large = Файл { $size } GiB — больше, чем программа читает за один раз ({ $limit } GiB)
load-memory-budget-exceeded = Текущая сцена и эти файлы займут около { $size } GiB; лимит импорта программы — { $limit } GiB. Закройте слои или загрузите меньше файлов.
load-memory-needs-larger-computer = Чтобы открыть это, нужно около { $size } GiB памяти, а на этом компьютере программе доступно { $limit } GiB. Откроет компьютер с памятью от { $memory } ГБ. Или закройте слои и загрузите меньше файлов.
load-action-failed-open = Не удалось открыть: { $detail }
load-action-failed-add = Не удалось добавить: { $detail }
load-superseded-parked-open = Ожидает более новый запрос на открытие: сначала ответьте на него

export-nothing-visible = Нет видимого для сохранения
export-unsupported-format = Неподдерживаемый формат
export-scene-saved = Сцена сохранена: { $path }
export-scene-saved-unmerged = Сцена сохранена (текстуры не объединены): { $path }
export-scene-failed-title = Не удалось сохранить сцену
export-scene-failed-summary = Не удалось сохранить сцену: { $detail }
export-layers-saved = { $written ->
    [one] Сохранён { $written } слой в { $dir }
    [few] Сохранено { $written } слоя в { $dir }
    [many] Сохранено { $written } слоёв в { $dir }
   *[other] Сохранено { $written } слоёв в { $dir }
}
export-layers-saved-failed = { $written ->
    [one] Сохранён { $written } слой в { $dir }
    [few] Сохранено { $written } слоя в { $dir }
    [many] Сохранено { $written } слоёв в { $dir }
   *[other] Сохранено { $written } слоёв в { $dir }
}; { $failed ->
    [one] { $failed } слой не записан
    [few] { $failed } слоя не записаны
    [many] { $failed } слоёв не записано
   *[other] { $failed } слоёв не записано
}
export-layers-saved-renamed = { $written ->
    [one] Сохранён { $written } слой в { $dir }
    [few] Сохранено { $written } слоя в { $dir }
    [many] Сохранено { $written } слоёв в { $dir }
   *[other] Сохранено { $written } слоёв в { $dir }
}; { $renamed ->
    [one] { $renamed } файл переименован, чтобы сохранить существующее
    [few] { $renamed } файла переименованы, чтобы сохранить существующее
    [many] { $renamed } файлов переименовано, чтобы сохранить существующее
   *[other] { $renamed } файлов переименовано, чтобы сохранить существующее
}
export-layers-saved-failed-renamed = { $written ->
    [one] Сохранён { $written } слой в { $dir }
    [few] Сохранено { $written } слоя в { $dir }
    [many] Сохранено { $written } слоёв в { $dir }
   *[other] Сохранено { $written } слоёв в { $dir }
}; { $failed ->
    [one] { $failed } слой не записан
    [few] { $failed } слоя не записаны
    [many] { $failed } слоёв не записано
   *[other] { $failed } слоёв не записано
}; { $renamed ->
    [one] { $renamed } файл переименован, чтобы сохранить существующее
    [few] { $renamed } файла переименованы, чтобы сохранить существующее
    [many] { $renamed } файлов переименовано, чтобы сохранить существующее
   *[other] { $renamed } файлов переименовано, чтобы сохранить существующее
}
mesh-exported-aligned = { $name } экспортирован в выровненной позиции как { $format }: { $path }
mesh-exported-aligned-warnings = { $name } экспортирован в выровненной позиции как { $format } (предупреждения: { $warnings }): { $path }
mesh-exported-unmoved = { $name } экспортирован (скан не сдвигался) как { $format }: { $path }
mesh-exported-unmoved-warnings = { $name } экспортирован (скан не сдвигался) как { $format } (предупреждения: { $warnings }): { $path }
mesh-warning-vertex-colors = цвета вершин не записаны
mesh-warning-uvs = UV не записаны
mesh-warning-texture-image = изображение текстуры не записано
mesh-warning-vertex-alpha = альфа вершин не записана
mesh-export-warnings = Предупреждения экспорта: { $warnings }
mesh-export-failed-title = Не удалось экспортировать слой
mesh-export-failed-summary = Не удалось экспортировать слой: { $detail }

## Repair card and toasts.

repair-title = Исправление сетки
repair-clean-headline = Нечего исправлять — сетка чистая
repair-line-welded = { $count ->
    [one] Сварена { $grouped } дублирующаяся вершина
    [few] Сварены { $grouped } дублирующиеся вершины
    [many] Сварено { $grouped } дублирующихся вершин
   *[other] Сварено { $grouped } дублирующихся вершин
}
repair-line-slivers = { $count ->
    [one] Удалена { $grouped } тонкая грань
    [few] Удалены { $grouped } тонкие грани
    [many] Удалено { $grouped } тонких граней
   *[other] Удалено { $grouped } тонких граней
}
repair-line-duplicate-faces = { $count ->
    [one] Удалена { $grouped } дублирующаяся грань
    [few] Удалены { $grouped } дублирующиеся грани
    [many] Удалено { $grouped } дублирующихся граней
   *[other] Удалено { $grouped } дублирующихся граней
}
repair-line-nonmanifold = { $count ->
    [one] Исправлено { $grouped } неманифолдное ребро
    [few] Исправлены { $grouped } неманифолдных ребра
    [many] Исправлено { $grouped } неманифолдных рёбер
   *[other] Исправлено { $grouped } неманифолдных рёбер
}
repair-line-bowtie = { $count ->
    [one] Разделена { $grouped } вершина-бабочка
    [few] Разделены { $grouped } вершины-бабочки
    [many] Разделено { $grouped } вершин-бабочек
   *[other] Разделено { $grouped } вершин-бабочек
}
repair-line-reoriented = { $count ->
    [one] Переориентирован { $grouped } треугольник
    [few] Переориентированы { $grouped } треугольника
    [many] Переориентировано { $grouped } треугольников
   *[other] Переориентировано { $grouped } треугольников
}
repair-line-flipped = { $count ->
    [one] Развёрнута { $grouped } вывернутая часть
    [few] Развёрнуты { $grouped } вывернутые части
    [many] Развёрнуто { $grouped } вывернутых частей
   *[other] Развёрнуто { $grouped } вывернутых частей
}
repair-line-debris = { $count ->
    [one] Удалена { $grouped } мусорная часть
    [few] Удалены { $grouped } мусорные части
    [many] Удалено { $grouped } мусорных частей
   *[other] Удалено { $grouped } мусорных частей
}
repair-line-pinholes = { $count ->
    [one] Закрыто { $grouped } точечное отверстие
    [few] Закрыты { $grouped } точечных отверстия
    [many] Закрыто { $grouped } точечных отверстий
   *[other] Закрыто { $grouped } точечных отверстий
}
repair-line-unused = { $count ->
    [one] Удалена { $grouped } неиспользуемая вершина
    [few] Удалены { $grouped } неиспользуемые вершины
    [many] Удалено { $grouped } неиспользуемых вершин
   *[other] Удалено { $grouped } неиспользуемых вершин
}
repair-open-rims = { $count ->
    [one] Осталась { $grouped } открытая кромка (граница скана)
    [few] Остались { $grouped } открытые кромки (граница скана)
    [many] Осталось { $grouped } открытых кромок (граница скана)
   *[other] Осталось { $grouped } открытых кромок (граница скана)
}
repair-skipped-rims = { $count ->
    [one] { $grouped } кромка не заполнена (непростой контур)
    [few] { $grouped } кромки не заполнены (непростой контур)
    [many] { $grouped } кромок не заполнено (непростой контур)
   *[other] { $grouped } кромок не заполнено (непростой контур)
}
repair-copy-title = Отчёт о ремонте — { $layer }
repair-copy-before = Было: { $vertices } вершин, { $triangles } треугольников
repair-copy-after = Стало: { $vertices } вершин, { $triangles } треугольников
repair-copy-welded = Дублирующиеся вершины сварены
repair-copy-slivers = Тонкие грани удалены
repair-copy-duplicate-faces = Дублирующиеся грани удалены
repair-copy-nonmanifold = Неманифолдные рёбра исправлены
repair-copy-bowtie = Вершины-бабочки разделены
repair-copy-reoriented = Треугольники переориентированы
repair-copy-flipped = Вывернутые части развёрнуты
repair-copy-debris = Мусорные части удалены
repair-copy-debris-faces = Мусорные грани удалены
repair-copy-pinholes = Точечные отверстия закрыты
repair-copy-unused = Неиспользуемые вершины удалены
repair-copy-open-rims = Осталось открытых кромок (граница скана)
repair-copy-skipped-rims = Кромки пропущены (непростой контур)
repair-toast-welded = { $count ->
    [one] Сварена { $count } вершина
    [few] Сварены { $count } вершины
    [many] Сварено { $count } вершин
   *[other] Сварено { $count } вершин
}
repair-toast-slivers = { $count ->
    [one] Удалена { $count } тонкая грань
    [few] Удалены { $count } тонкие грани
    [many] Удалено { $count } тонких граней
   *[other] Удалено { $count } тонких граней
}
repair-toast-duplicate-faces = { $count ->
    [one] { $count } дублирующаяся грань
    [few] { $count } дублирующиеся грани
    [many] { $count } дублирующихся граней
   *[other] { $count } дублирующихся граней
}
repair-toast-nonmanifold = { $count ->
    [one] Исправлено { $count } неманифолдное ребро
    [few] Исправлены { $count } неманифолдных ребра
    [many] Исправлено { $count } неманифолдных рёбер
   *[other] Исправлено { $count } неманифолдных рёбер
}
repair-toast-bowtie = { $count ->
    [one] Разделена { $count } бабочка
    [few] Разделены { $count } бабочки
    [many] Разделено { $count } бабочек
   *[other] Разделено { $count } бабочек
}
repair-toast-reoriented = { $count ->
    [one] Переориентирован { $count } треугольник
    [few] Переориентированы { $count } треугольника
    [many] Переориентировано { $count } треугольников
   *[other] Переориентировано { $count } треугольников
}
repair-toast-flipped = { $count ->
    [one] Развёрнута { $count } вывернутая часть
    [few] Развёрнуты { $count } вывернутые части
    [many] Развёрнуто { $count } вывернутых частей
   *[other] Развёрнуто { $count } вывернутых частей
}
repair-toast-debris = { $count ->
    [one] Удалена { $count } мусорная часть
    [few] Удалены { $count } мусорные части
    [many] Удалено { $count } мусорных частей
   *[other] Удалено { $count } мусорных частей
}
repair-toast-pinholes = { $count ->
    [one] Закрыто { $count } точечное отверстие
    [few] Закрыты { $count } точечных отверстия
    [many] Закрыто { $count } точечных отверстий
   *[other] Закрыто { $count } точечных отверстий
}
repair-toast-unused = { $count ->
    [one] Удалена { $count } неиспользуемая вершина
    [few] Удалены { $count } неиспользуемые вершины
    [many] Удалено { $count } неиспользуемых вершин
   *[other] Удалено { $count } неиспользуемых вершин
}
repair-toast-skipped = { $count ->
    [one] Пропущена { $count } кромка (непростой контур)
    [few] Пропущены { $count } кромки (непростой контур)
    [many] Пропущено { $count } кромок (непростой контур)
   *[other] Пропущено { $count } кромок (непростой контур)
}
repair-toast-done = Отремонтировано { $layer }: { $parts }
repair-toast-clean-rims = Скан уже чист: { $layer }, { $count ->
    [one] { $count } открытая кромка
    [few] { $count } открытые кромки
    [many] { $count } открытых кромок
   *[other] { $count } открытых кромок
}
repair-toast-clean = Скан уже чист: { $layer }
repair-edit-busy = Слой уже редактируется
repair-units-unconfirmed = Единицы слоя { $layer } не подтверждены, поэтому его размер неизвестен. Подтвердите миллиметры или метры в меню этого слоя и запустите ремонт снова
repair-edit-failed-title = Не удалось изменить слой
repair-edit-failed-summary = Не удалось изменить слой: { $detail }
edit-locked-status = { $status } (без отмены: снимок слишком велик)

## Layers overlay, layer menu, scene menu.

layers-title = Слои
layers-count = { $count ->
    [one] { $count } слой
    [few] { $count } слоя
    [many] { $count } слоёв
   *[other] { $count } слоёв
}
layers-row-hide = Скрыть слой
layers-row-show = Показать слой
layers-row-opacity = Прозрачность слоя
layers-row-remove = Удалить слой

layer-menu-next-tint = Следующий оттенок
layer-menu-hide-colors = Скрыть цвета скана
layer-menu-show-colors = Показать цвета скана
layer-menu-disable-texture = Отключить текстуру
layer-menu-show-texture = Показать текстуру
layer-menu-mesh-editing = Редактирование сетки
layer-menu-split-bridge = Разделить мост…
layer-menu-repair = Исправление сетки
layer-menu-flip-normals = Отразить нормали
layer-menu-export = Экспорт слоя…
layer-menu-hide-wireframe = Скрыть каркас
layer-menu-show-wireframe = Каркас поверх
layer-menu-remove = Удалить слой

scene-menu-title = Сцена
scene-menu-save = Сохранить сцену как…
scene-menu-save-each = Сохранить каждый слой…
scene-menu-reset = Сбросить позиции
scene-menu-fit = Вписать вид

## Mesh editor palette.

meshedit-tab-edit = Редактирование сетки
meshedit-tab-sculpt = Скульптинг
meshedit-cancel-session = Отменить сессию (изменения будут отменены)
meshedit-section-selection = Выбор
meshedit-section-edit-selection = Правка выбора
meshedit-section-close-holes = Закрытие отверстий
meshedit-section-sculpt = Скульптинг
meshedit-cell-lasso = Лассо
meshedit-cell-lasso-hint = Произвольный контур: клик ставит точки, двойной клик замыкает · Shift снимает пометку
meshedit-cell-object = Объект
meshedit-cell-object-hint = Клик по целому объекту многосоставного STL · Shift снимает пометку
meshedit-cell-surface = Поверхность
meshedit-cell-surface-hint = Помечать только видимую лицевую поверхность
meshedit-cell-through = Насквозь
meshedit-cell-through-hint = Помечать сквозь сетку, включая скрытые стороны
meshedit-cell-all = Все
meshedit-cell-all-hint = Пометить все грани (Ctrl+A)
meshedit-cell-none = Ничего
meshedit-cell-none-hint = Снять пометку
meshedit-cell-invert = Инверсия
meshedit-cell-invert-hint = Поменять помеченные и непомеченные грани местами
meshedit-cell-delete = Удалить
meshedit-cell-delete-hint = Удалить помеченные грани
meshedit-cell-crop = Обрезать
meshedit-cell-crop-hint = Оставить только помеченную область, остальное удалить
meshedit-cell-cut = Вырезать
meshedit-cell-cut-hint = Переместить помеченные грани в новую сетку — исходная остаётся
meshedit-cell-separate = Разделить
meshedit-cell-separate-hint = Разбить помеченную область на сетки по связным частям
meshedit-cell-close-holes = Закрыть отверстия
meshedit-cell-close-holes-hint = Закрывать отверстия, только если выбраны окружающие грани. Границы скана остаются открытыми.
meshedit-sculpt-addremove = Добавить / Удалить
meshedit-sculpt-addremove-hint = Наращивать материал перетаскиванием по скану; Shift убирает. Ctrl/⌘+Shift мягко выравнивает мелкие неровности. Shift+колесо меняет размер, Ctrl+колесо — силу. Клавиша: 1.
meshedit-sculpt-smooth = Сгладить
meshedit-sculpt-smooth-hint = Разглаживает поверхность протяжкой; Shift усиливает сглаживание. Shift+колесо — размер, Ctrl+колесо — сила. Клавиша: 2.
meshedit-section-sculpt-tip = Наконечник
meshedit-sculpt-tip-ball = Шар
meshedit-sculpt-tip-ball-hint = Круглый отпечаток: сильнее всего в центре, затухает к краю.
meshedit-sculpt-tip-knife = Нож
meshedit-sculpt-tip-knife-hint = Узкое лезвие, расширяющееся поперёк направления штриха.
meshedit-sculpt-tip-cylinder = Цилиндр
meshedit-sculpt-tip-cylinder-hint = Плоский отпечаток с мягким краем для выравнивания грани.

meshedit-slider-size = Размер
meshedit-slider-size-hint = Размер кисти (Shift + колесо мыши)
meshedit-slider-force = Сила
meshedit-slider-force-hint = Сила кисти (Ctrl + колесо мыши)
meshedit-limit-value = Максимальный периметр
meshedit-limit-label = лимит
meshedit-limit-checkbox-hint = Ограничить исправление кромками не больше этого периметра
meshedit-limit-drag-hint = Выкл закрывает все безопасные отверстия в выбранной области; граница скана остаётся открытой
meshedit-status-unsaved = Несохранённые правки
meshedit-status-unsaved-hint = Неприменённые правки: «Готово» применяет, «Отмена» откатывает
meshedit-status-hint-sculpt = Перетаскивайте по поверхности для скульптинга · ПКМ вращает
meshedit-status-hint-object = Кликните объект, чтобы выбрать целиком · Shift снимает пометку
meshedit-status-hint-lasso = Клик обводит · двойной клик замыкает · Shift снимает пометку
meshedit-status-hint-default = Перетащите рамку для пометки · Shift снять · Del удалить
meshedit-session-undo = Назад
meshedit-session-undo-hint = Отменить последнюю правку сетки (Ctrl+Z)
meshedit-session-redo = Вперёд
meshedit-session-redo-hint = Вернуть отменённую правку сетки (Ctrl+Y)
meshedit-session-cancel = Отмена
meshedit-session-cancel-hint = Отбросить все правки сессии
meshedit-session-done = Готово
meshedit-session-done-hint = Применить правки и закрыть редактор

## Align Scans window.

align-tab-auto = Авто
align-tab-manual = Вручную
align-constraint-free = Свободно
align-constraint-free-hint = Перетаскивайте скан в любом направлении
align-constraint-z = Вертикаль
align-constraint-z-hint = Перетаскивайте только вдоль вертикальной оси
align-constraint-xy = Плоскость
align-constraint-xy-hint = Перетаскивайте только в горизонтальной плоскости
align-manual-drag-hint = Перетащите скан, чтобы сдвинуть · Ctrl+перетаскивание поворачивает его вокруг центра вслед за курсором; у края — вращает в плоскости экрана
align-undo = Назад
align-undo-hint = На шаг назад
align-redo = Вперёд
align-redo-hint = На шаг вперёд
align-prompt-moving = Кликните подвижный скан
align-prompt-other = Та же точка, другой скан
align-prompt-alternate = Ставьте пары точек
align-prompt-hint = Кликайте поочерёдно точки в одинаковых позициях на двух сетках
align-prompt-drag = Тяните скан
align-prompt-more = Ещё одна пара
align-orient-any = Любые
align-orient-facing = Встречно
align-orient-same = Вместе
align-prompt-placed = { $count ->
    [one] Поставлена { $count } стрелка
    [few] Поставлены { $count } стрелки
    [many] Поставлено { $count } стрелок
   *[other] Поставлено { $count } стрелок
}
align-back = Назад
align-back-hint = Отменить стрелку — клик ПКМ в виде делает то же самое
align-clear = Очистить
align-clear-hint = Убрать все стрелки и выбрать два скана заново — сканы остаются на месте
align-fit-perform = По точкам
align-fit-perform-hint = Двигать сетку на стрелки — нужно не меньше двух стрелок
align-fit-refine = Уточнить
align-fit-refine-hint = Уточнить текущую грубую посадку по близким совпадающим участкам. Сначала совместите по точкам или пропустите этот шаг, если сканы уже рядом. Проверьте результат перед подтверждением
align-max-influence = Макс. влияние
align-max-influence-hint = На карте отклонений измеряется только поверхность в пределах этой дистанции до неподвижного скана. Большое значение может ухудшить результат
align-orientation-match = Ориентация поверхностей должна совпадать
align-orientation-inverted = Ориентация поверхностей должна совпадать при инверсии
align-orientation-ignored = Ориентация поверхностей игнорируется
align-orientation-either-hint = Принимает любую направленность. Расчёт часто занимает заметно больше времени
align-exclude = Исключить
align-exclude-hint = Закрасить поверхность, которую совмещение должно игнорировать
align-commit-cancel = Отмена
align-commit-cancel-hint-moved = Вернуть все сканы на место и закрыть — Ctrl+Z вернёт сопоставление
align-commit-cancel-hint-clean = Закрыть ничего не меняя
align-commit-done = Готово
align-commit-done-hint = Сохранить сопоставление и закрыть — экспортируйте скан для записи на диск

## Deviation map.

align-map-heatmap = Теплокарта
align-map-heatmap-hint = Окрасить один скан по расстоянию до другого
align-map-requires-refine = Сначала нажмите «Уточнить»
align-map-max = макс
align-map-min = мин
align-map-not-measured = не измерено
align-map-not-measured-hint = На другом скане нет поверхности в досягаемости этих вершин. Зуб или мост только на одном скане — обычная причина, и это не ошибка: измерять там нечего.

## Align roles, brush, mask commands, align status lines.

align-pair-decided = { $moving } → { $fixed }
align-pair-guessed = { $moving } → { $fixed } (предположение)
align-pair-hint-decided = { $moving } двигается, { $fixed } остаётся
align-pair-hint-guessed = Пока кликов нет, инструмент предположил по порядку открытия файлов. Первый клик решает: { $moving } двигается, { $fixed } остаётся
align-pair-swap = Поменять
align-pair-swap-hint = Совместить наоборот — стрелки двигаются вместе

align-brush-title = Кисть
align-brush-close = Закрыть кисть — пометки сохранятся
align-brush-mesh-selection = Выбор сетки
align-brush-moving = Подвижный
align-brush-fixed = Неподвижный
align-brush-both = Оба
align-brush-both-hint = Красить и применять на обоих сканах — мазок ложится на поверхность под курсором
align-brush-size = Размер
align-brush-inverse = Стирать
align-brush-inverse-hint = Простое перетаскивание стирает вместо пометки. Shift инвертирует снова
align-brush-auto-radius = Авторадиус
align-brush-auto-radius-hint = Радиус области сетки у каждого конца стрелки
align-brush-size-status = Кисть { $size } мм
align-status-no-summary = Нет сопоставимой поверхности

align-mask-fit-everywhere = Везде
align-mask-fit-everywhere-hint = Снять все пометки
align-mask-fit-everywhere-report =
    Пометки сняты
    совмещение по всему скану
align-mask-fit-everywhere-report-one = { $name }: разметка очищена
align-mask-fit-nowhere = Нигде
align-mask-fit-nowhere-hint = Пометить всю сетку — совмещение не даст эффекта
align-mask-fit-nowhere-report =
    Вся сетка помечена
    совмещение не даст эффекта
align-mask-fit-nowhere-report-one = { $name }: весь скан исключён из совмещения
align-mask-invert = Обратить
align-mask-invert-hint = Пометить непомеченные области и наоборот
align-mask-invert-report = Пометки инвертированы
align-mask-invert-report-one = { $name }: разметка инвертирована
align-mask-automatic = Авто
align-mask-automatic-hint = Совмещать только по малой области у концов стрелок
align-mask-automatic-report = Совмещение только у концов стрелок
align-mask-automatic-report-one = { $name }: совмещение только вокруг концов стрелок
align-mask-automatic-empty =
    Совмещение по всей поверхности
    область накрыла весь скан, поэтому ничего не исключено

align-status-half-dropped = Незавершённая стрелка убрана
align-status-turned = Пара развёрнута
align-status-cleared = Пара очищена
align-status-two-scans = Два скана в виде — кликните по точке на каждом для пары
align-status-no-surface =
    Здесь нет поверхности
    У облака точек нет поверхности для пары
align-status-moved = Точка сдвинута
align-status-wrong-scan =
    Третий скан
    Этот скан не из этой пары — нажмите «Очистить» и начните заново
align-status-one-scan = Один из сканов
align-status-place-first =
    Сначала кликните оба
    Сначала поставьте по точке на каждом скане
align-status-scaled =
    Скан с масштабом
    Этот скан несёт масштабированное размещение, его нельзя сопоставить
align-status-pose-refused =
    Скан недоступен
    Подгонка завершена, но скан, для которого она была, уже недоступен
align-status-worker-unavailable =
    Совмещение остановилось
    Воркер совмещения остановился — перезапустите инструмент совмещения
align-fit-busy = Совмещение уже идёт — окно разблокируется, когда оно завершится
align-status-measure-dropped =
    Измерение сброшено
    цветами владеет кисть пометок
align-status-measure-unavailable =
    Измерение не применено
    скан изменился; снова нажмите «Уточнить»
align-status-map-elsewhere =
    Теплокарта убрана
    Теплокарта убрана: здесь поза может измениться — нажмите «Уточнить» ещё раз, чтобы вернуть её

## Align result status lines.

align-status-measured = Теплокарта обновлена
align-status-aligned-points = Совмещено по точкам
align-status-aligned =
    Совмещено по точкам
    нажмите «Уточнить», чтобы посадить поверхности.
align-status-refined = Точное совмещение готово
align-status-remeasure =
    { $reason }
    нажмите «Уточнить», чтобы измерить заново
align-status-settings-changed = Настройки сопоставления изменены
align-status-visibility-changed = Видимость выбранного скана изменена
align-drag-moving = Перемещение { $name } вручную
align-drag-unrecorded =
    Не попало в историю
    Перемещено вручную, но шаг не попал в историю — Ctrl+Z не отменит его
align-drag-moved =
    Перемещение вручную: { $name }, сдвиг { $moved } мм
    (Ctrl+Z отменяет)
align-status-moved-hand = Перемещено вручную
align-status-scan-changed = Скан изменился
align-status-hidden =
    Слой скрыт: { $name }
    покажите его, чтобы совмещать по нему
align-status-markings-changed = Пометки изменены
align-status-place-arrow-first =
    Сначала поставьте стрелку
    Поставьте хотя бы одну стрелку перед автопометкой

## Unsaved-work guards and error dialog buttons.

guard-replace-title = Идёт редактирование
guard-replace-headline-session = Не сохранено: { $layer }
guard-replace-headline-one = 1 слой не сохранён
guard-replace-headline-many = Не сохранено слоёв: { $count }
guard-replace-detail =
    Правки будут потеряны.
    Открытие сцены закрывает сессию и отбрасывает несохранённые правки.
guard-replace-destructive = Отбросить и открыть
guard-remove-headline = Не сохранено: { $layer }
guard-remove-detail =
    Правки слоя пропадут.
    Удаление слоя отбрасывает его несохранённые правки.
guard-remove-destructive = Отбросить и удалить
guard-save = Сохранить…
guard-cancel = Отмена

error-retry-graphics = Попробовать снова
error-close = Закрыть
error-details = Сведения об ошибке
error-copy-details = Копировать сведения

about-website = Сайт
about-source = Исходники
about-licenses = Сторонние лицензии
about-license-kind = Apache License 2.0
about-graphics = Графика: { $adapter }

## Mesh-edit operations, undo/redo, sculpt, measure, cut ruler, scene menu.

edit-select-faces-first = Сначала выберите грани сетки
edit-no-changes = Без изменений: { $layer }
edit-apply-failed-title = Не удалось изменить выбор
edit-apply-failed-summary = Не удалось изменить выбор: { $detail }
edit-selected-faces = { $faces ->
    [one] Выбрана { $faces } грань
    [few] Выбраны { $faces } грани
    [many] Выбрано { $faces } граней
   *[other] Выбрано { $faces } граней
}
edit-selected-faces-across = { $faces ->
    [one] Выбрана { $faces } грань в { $layers } слоях
    [few] Выбраны { $faces } грани в { $layers } слоях
    [many] Выбрано { $faces } граней в { $layers } слоях
   *[other] Выбрано { $faces } граней в { $layers } слоях
}

holes-nothing = Нечего закрывать: { $layer }
holes-partial = { $segments }, не закрыто: { $layer }
holes-closed = { $filled ->
    [one] Закрыто { $filled } отверстие
    [few] Закрыты { $filled } отверстия
    [many] Закрыто { $filled } отверстий
   *[other] Закрыто { $filled } отверстий
}
holes-closed-detail = { $closed }: { $layer }
holes-closed-segments = { $closed } ({ $segments }): { $layer }
holes-seg-healed = { $n ->
    [one] Залечена { $n } щербина
    [few] Залечены { $n } щербины
    [many] Залечено { $n } щербин
   *[other] Залечено { $n } щербин
}
holes-seg-border = граница скана оставлена открытой
holes-seg-oversize-limit = { $n ->
    [one] { $n } отверстие больше лимита { $limit } мм
    [few] { $n } отверстия больше лимита { $limit } мм
    [many] { $n } отверстий больше лимита { $limit } мм
   *[other] { $n } отверстий больше лимита { $limit } мм
}
holes-seg-oversize = { $n ->
    [one] { $n } отверстие слишком велико
    [few] { $n } отверстия слишком велики
    [many] { $n } отверстий слишком велики
   *[other] { $n } отверстий слишком велики
}
holes-seg-damaged = { $n ->
    [one] Пропущена { $n } повреждённая кромка
    [few] Пропущены { $n } повреждённые кромки
    [many] Пропущено { $n } повреждённых кромок
   *[other] Пропущено { $n } повреждённых кромок
}
holes-seg-partial = { $n ->
    [one] { $n } отверстие попало в выбор не целиком
    [few] { $n } отверстия попали в выбор не целиком
    [many] { $n } отверстий попало в выбор не целиком
   *[other] { $n } отверстий попало в выбор не целиком
}
batchedit-delete = Выбор удалён
batchedit-crop = Обрезано по выбору
batchedit-cut = Выбор вырезан в новый слой
batchedit-separate = Выбор разделён
batchedit-invert = Нормали отражены
batch-close-holes = Закрыты безопасные внутренние отверстия
batch-delete = Выбор удалён
batch-crop = Обрезано по выбору
batch-cut = Выбор вырезан
batch-separate = Выбор разделён
batch-edited = Выбор изменён
batchedit-edited = Слой изменён
edit-applied-status = { $action }: { $layer }
batchedit-status = { $label } на { $n ->
    [one] { $n } видимом слое
    [few] { $n } видимых слоях
    [many] { $n } видимых слоях
   *[other] { $n } видимых слоях
}

select-covers-all = Выбор уже покрывает всю сетку: { $layer }
select-covers-remove = Выбор покрывает всю сетку — вместо этого удалите слой: { $layer }
select-splits = Выбор распадается на несколько частей ({ $parts }) — уточните выбор: { $layer }
select-texture-budget = Разделение на { $parts } частей скопировало бы текстуру сверх лимита памяти — уточните выбор: { $layer }
select-faces-cannot = Нельзя выбрать грани: { $layer }

undo-nothing = Нечего отменять
redo-nothing = Нечего возвращать
undo-undid = Правка сетки отменена: { $layer }
undo-unavailable = Отмена недоступна — сцена изменилась после этого шага: { $layer }
redo-redid = Правка сетки возвращена: { $layer }
redo-unavailable = Возврат недоступен — сцена изменилась после этого шага: { $layer }

sculpt-armed-addremove = Добавить/Удалить: перетаскивайте для наращивания, Shift убирает; Ctrl/⌘+Shift мягко выравнивает мелкие неровности
sculpt-armed-smooth = Сгладить: перетаскивайте для расслабления, Shift усиливает сглаживание
sculpt-off = Скульптинг выкл
sculpt-applied-undo = Скульптинг применён (Ctrl+Z отменяет)
sculpt-applied-locked = Скульптинг применён (без отмены: снимок слишком велик)
sculpt-failed-title = Скульптинг не выполнен
sculpt-failed = Скульптинг недоступен для этого слоя: { $detail }
sculpt-worker-stopped = Воркер скульптинга остановлен: { $detail }
sculpt-preparing = Подготовка скульптинга…
sculpt-nonuniform-scale = Скульптинг требует равномерного масштаба сетки
sculpt-failure-worker-panicked = Воркер скульптинга аварийно завершён: { $detail }
sculpt-failure-spawn = Не удалось запустить воркер скульптинга: { $detail }
sculpt-failure-kernel-pool = Не удалось создать пул ядер скульптинга: { $detail }
sculpt-failure-missing-undo-baseline = У штриха скульптинга нет базы для отмены
sculpt-failure-shadow-poisoned = Блокировка тени скульптинга отравлена
sculpt-failure-shadow-shape = Тень скульптинга больше не соответствует рабочей сетке
sculpt-failure-invalid-vertex-index = Воркер скульптинга вернул недопустимый индекс вершины
sculpt-failure-worker-state-poisoned = Состояние воркера скульптинга повреждено — перезапустите скульптинг
sculpt-failure-vertex-count-changed = Результат скульптинга изменил число вершин
sculpt-failure-topology-rebuild = Не удалось восстановить топологию скульптинга: { $detail }
sculpt-worker-unavailable = Воркер скульптинга недоступен
sculpt-input-overflow = Штрих отменён: слишком много быстрых изменений кисти. Повторите штрих.
sculpt-finishing = Завершение штриха скульптинга…
sculpt-finishing-history = Завершение скульптинга перед изменением истории…
sculpt-lasso-armed = Лассо включено: клик или перетаскивание обводит; Enter, двойной клик или клик по начальной точке замыкает
sculpt-lasso-off = Лассо выключено
sculpt-object-on = Выбор объекта: кликните объект для выбора целиком
sculpt-object-off = Выбор объекта выкл
sculpt-selection-cleared = Выбор снят
sculpt-through-on = Выбор сквозь сетку
sculpt-through-off = Выбор поверхности

## Session close-outs and layer shortcuts.
session-applied = Сессия редактирования сетки применена
session-reverted = Сессия редактирования сетки отменена
edit-session-busy = Сначала завершите или отмените сессию редактирования
layers-none-hidden = Нет скрытых слоёв для возврата
layer-opaque-again = Снова непрозрачный: { $label }
layer-translucent = Полупрозрачный: { $label } (Shift+СКМ возвращает)
layer-restored = Снова видимый: { $label }
layer-hidden = Скрыт: { $label } (Shift+Ctrl+СКМ возвращает)
layer-unnamed = слой { $n }
layer-removed = Слой удалён: { $label }
layer-face-selection = Выбор граней: { $label }

measure-distance = Расстояние: { $len }
measure-perpendicular = Перпендикуляр: { $len }
measure-to-line = До линии: { $len }, угол { $angle }
measure-line-angle = Конец на линии
measure-line-angle-free = Любой угол
measure-line-angle-right = 90°
measure-line-angle-hint = Как линейка встречает линию другой линейки. С любым углом конец встаёт туда, где вы щёлкнули на линии, и показывается угол; при 90° это основание перпендикуляра.
measure-line-angle-shift = пока зажат — другой вариант
measure-thickness = Толщина стенки: { $len }
measure-open-wall = Открытая поверхность: нет встречной стенки вдоль внутренней нормали
measure-open-no-opposite-wall = открыто: нет противоположной стенки
measure-cannot-probe = Здесь нельзя измерить: вырожденная геометрия
measure-cleared = Измерения очищены

cut-lines = Линии
section-panel-title = Сечение
cut-mesh = Сетка
cut-dist = Расст
cut-dist-hint = Расстояние: клик по двум точкам
cut-thick = Толщ
cut-thick-hint = Толщина стенки: клик по точке контура
cut-close-section = Закрыть сечение
cut-snap = Привязка
cut-snap-hint = Магнит: клики прилипают к контуру сечения
cut-empty = Нет пересечения
cut-footer-distance = Перетаскивание = панорама · клик 2 т. = расстояние · ПКМ очистить · колесо = масштаб
cut-footer-thickness = Перетаскивание = панорама · клик контур = толщина · ПКМ очистить · колесо = масштаб

## Bridge split panel and align session close-outs.

bridge-panel-title = Разделение моста
bridge-mode-place = Установите диск
bridge-mode-calculating = Расчёт…
bridge-mode-ready = Готово
bridge-mode-failed = Попытка разделения не удалась
bridge-kerf = Зазор
bridge-disc-size = Размер диска
bridge-cancel = Отмена
bridge-apply = Разделить мост
bridge-err-miss = Диск мимо моста. Сдвиньте его в коннектор.
bridge-err-tangent = Диск лишь касается поверхности. Проведите его сквозь коннектор.
bridge-err-small = Диаметр диска { $have } мм; здесь нужно минимум { $need } мм.
bridge-err-limit = Для реза нужен диск { $need } мм, что выше безопасного лимита { $max } мм.
bridge-err-no-result = Разделение попытались выполнить с сохранением исходной поверхности, но пригодного результата нет. Исходная сетка сохранена.
bridge-err-invalid-cut = Разделение попытались выполнить, но рез не прошёл проверку. Исходная сетка сохранена.
bridge-err-invalid-side = Разделение попытались выполнить, но проверка для { $side } не прошла. Исходная сетка сохранена.
bridge-err-gap = Разделение попытались выполнить, но запрошенный зазор не сохранён. Исходная сетка сохранена.
bridge-err-empty = У выбранного слоя нет треугольной сетки для разделения.
bridge-err-invalid = Настройки диска неверны. Сбросьте инструмент и попробуйте снова.
bridge-err-unusable = Разделение не дало пригодного результата. Исходная сетка сохранена.

align-session-canceled = Сопоставление отменено — все сканы вернулись на место (Ctrl+Z вернёт обратно)
align-session-closed = Сопоставление закрыто
align-session-closed-running = Сопоставление закрыто — подгонка ещё шла и была сброшена, сканы остались точно такими, какими вы их видели
align-session-kept = Сопоставление сохранено — сохраните скан для записи на диск

recent-clear = Очистить недавние
jump-list-recent-scans = Недавние сканы

scene-already-origin = Все слои уже в исходной позиции
scene-positions-reset = Позиции слоёв сброшены (Ctrl+Z отменяет)

## Settings panel, bridge split, render error, tint.

settings-header = Настройки
settings-section-files = Файлы и экспорт
settings-remember-export = Запоминать папку экспорта
settings-remember-export-hint = Использовать ту же папку после перезапуска OccluView
settings-section-scene = Вид и навигация
settings-frame-on-open = Вписывать сцену при открытии
settings-frame-on-open-hint = Возвращать камеру к домашнему виду, когда новый файл заменяет сцену
settings-double-click = Двойной клик перецентрирует вид
settings-double-click-hint = Двойной клик возвращает камеру к выбранной точке
settings-orbit = Скорость вращения
settings-orbit-hint = Как быстро вид вращается при перетаскивании правой кнопкой
settings-zoom = Скорость масштаба
settings-zoom-hint = Насколько каждое деление колеса приближает
settings-scroll = Прокрутка
settings-scroll-pan = Панорамирование
settings-scroll-zoom = Масштаб
settings-background = Фон
settings-bg-gray = Серый
settings-bg-white = Белый
settings-bg-dark = Тёмный
settings-ghost = Призрак отрезанной стороны
settings-ghost-hint = В сечении показывать удалённую сторону полупрозрачным призраком
settings-measurements = Измерения
settings-section-appearance = Внешний вид
settings-theme = Тема
settings-theme-light = Светлая
settings-theme-dark = Тёмная
settings-scale = Масштаб интерфейса
settings-scale-hint = Масштабирует все элементы; 1,0 оставляет системный масштаб
settings-section-mesh = Редактирование сетки
settings-remember-brush = Запоминать кисть скульптинга
settings-remember-brush-hint = Хранить ползунки размера и силы между сессиями
settings-section-updates = Обновления
settings-check-auto = Проверять при запуске
settings-check-now = Проверить
settings-check-disabled-hint = Проверка обновлений отключена окружением
settings-check-busy-hint = Проверка обновления уже идёт
settings-update-disabled = Отключено окружением
settings-update-checking = Проверка…
settings-update-current = Актуально
settings-update-skipped = Версия пропущена
settings-update-failed = Не удалось проверить
settings-save-error = Не удалось сохранить настройки. Повторная попытка…
settings-save-error-hint = Файл настроек сейчас недоступен
settings-shortcuts = Горячие клавиши
settings-shortcuts-hint = Справка по клавиатуре и мыши (F1)
settings-about = Об OccluView

bridge-busy = Сначала завершите или отмените разделение моста
bridge-active = Разделение моста уже активно
bridge-target-gone = Цель разделения моста больше недоступна
bridge-needs-mesh = Для разделения моста нужна видимая треугольная сетка
bridge-place-disc = Разделение моста: установите диск-разделитель
bridge-canceled-scene = Разделение моста отменено: сцена закрыта
bridge-canceled-camera = Разделение моста отменено: камера недоступна
bridge-canceled-changed = Разделение моста отменено: исходная сетка изменилась
bridge-canceled = Разделение моста отменено
bridge-calculating = Разделение моста: расчёт…
bridge-unavailable = Разделение моста временно недоступно
bridge-preview-stale = Предпросмотр разделения устарел
bridge-not-applied = Разделение моста не применено
bridge-complete = Разделение моста завершено
bridge-complete-surface = Разделение моста завершено (поверхностный результат; естественные границы сохранены)
bridge-complete-locked = Разделение моста завершено (без отмены: снимок слишком велик)

render-failed-title = Не удалось отрисовать сцену
render-failed-summary = Файл открыт, но вьюпорт отрисовать не удалось.
render-failed-status = Отрисовка не удалась

tint-choose = Выбрать оттенок
tint-group-model = Модель
tint-group-overlays = Контрастные наложения
tint-color-stone-iv = Камень IV
tint-color-baked = Обожжённый
tint-color-plaster = Штукатурка
tint-color-sage = Шалфей
tint-color-wax = Воск
tint-color-glacier = Ледник
tint-color-coral = Коралл
tint-color-mint = Мята
tint-color-lilac = Сирень
tint-color-amber = Янтарь
tint-color-cobalt = Кобальт
tint-color-tangerine = Мандариновый
tint-color-violet = Фиолетовый
tint-color-lime = Лаймовый
tint-color-teal = Бирюзовый
tint-color-magenta = Пурпурный
tint-color-crimson = Малиновый
tint-color-slate = Сланцевый

## Transient status messages: brush, lasso, loading, GPU, align jobs.
brush-no-mesh = Кликните по точке на каждой сетке, затем красьте на любой
lasso-dropped = Контур лассо сброшен
lasso-needs-points = Лассо нужно минимум 3 точки
loading-scene = Загрузка сцены…
gpu-failed-status = Драйвер видеокарты сообщил о проблеме
gpu-retry-status = Повтор графики — если проблема остаётся, сохраните работу и перезапустите OccluView
gpu-failed-title = Проблема графики
gpu-failed-summary = Драйвер видеокарты сообщил о проблеме при отрисовке. Вид может быть неполным. Сохраните работу и перезапустите OccluView, если повторится.
align-job-align = Сопоставление…
align-job-refine = Уточнение…
align-job-measure = Измерение…
align-markings-dropped =
    Пометки сброшены
    поверхность скана изменилась после закраски

## Worker-built align failures.

align-fail-no-surface-fixed =
    Неподвижный: нет поверхности
    У неподвижного скана нет пригодной поверхности
align-fail-no-surface-moving =
    Подвижный: нет поверхности
    У подвижного скана нет пригодной поверхности
align-fail-recolor =
    Теплокарта отброшена
    Измерение сброшено до окраски
align-fail-unobservable =
    Теплокарта ненадёжна
    Поверхность недостаточно наблюдаема для надёжной теплокарты
align-fail-unvalidated =
    Сканы слишком большие
    Точное совмещение не запустилось — сканы слишком большие или проверка заняла слишком много времени
align-fail-incomplete =
    Уточнение не закончено
    Точное совмещение не завершилось. Запустите его снова.
align-reject-toofew =
    Мало стрелок
    Поставьте больше пар стрелок или приблизьте сканы
align-reject-toomany =
    Слишком много стрелок
    Используйте не более 128 пар стрелок
align-reject-unpaired =
    Завершите каждую стрелку
    Завершите обе стороны каждой пары стрелок
align-reject-degenerate-plain =
    Разнесите точки шире
    Разнесите точки сопоставления по поверхности
align-reject-unit =
    Разные единицы
    Сканы используют разные единицы измерения
align-reject-apart =
    Сканы слишком далеко
    Проверьте пары стрелок и приблизьте сканы
align-reject-inconsistent =
    Стрелки не согласуются
    Стрелки не согласуются — проверьте, что каждая соединяет одну и ту же точку на обоих сканах
align-reject-nonfinite =
    Неверная точка
    Выбранная точка или поверхность недействительны
align-status-stepped = Прошлись по истории
align-status-moving-hand = Двигаем вручную

## Окклюзионные контакты: правый клик по скану показывает, где он встречает антагониста.
## Режим меток окрашивает только полосу контакта; режим сближения окрашивает более широкое поле зазора и глубины.
layer-menu-contacts = Показать контакты
layer-menu-hide-contacts = Скрыть контакты

contact-title = Окклюзионные контакты
contact-close-hint = Закрыть чтение и снять отметки с обоих сканов
contact-against = { $subject } относительно { $antagonist }
contact-unknown-layer = скан, который больше не открыт

contact-mode-marks = Контакты
contact-mode-marks-hint = Где поверхности смыкаются, с цветом по глубине контакта — остальное остаётся чистым, как после артикуляционной бумаги
contact-mode-approach = Сближение
contact-mode-approach-hint = Насколько близко встречный скан везде, включая глубину контакта

contact-load-label = красный при
unit-um-suffix = мкм
unit-mm-suffix = мм
unit-mm2-suffix = мм²
unit-inches-suffix = дюйм
measure-not-available = н/д
sculpt-prepare-worker-stopped = Процесс подготовки скульптуры неожиданно остановился.
contact-load-hint = Глубина, при которой шкала достигает красного. Сдвиг перекрашивает уже измеренную карту — без повторного измерения.
contact-flatten = Один цвет на контакт
contact-flatten-hint = Свести каждый отпечаток контакта к его самой глубокой точке. Выключено — сохраняется распределение глубины внутри отпечатка.
# Label above the list of layers a contact reading can be measured against.
contact-antagonist-pick = Измеряется относительно
contact-antagonist-pick-hint = Ближайший скан выбирается автоматически. Выберите другой слой, чтобы измерять относительно него.

contact-legend-deepest = { $mm } мм в смыкание

contact-stats-area = Площадь контакта
contact-stats-contacts = Контакты
contact-stats-deepest = Самая глубокая

contact-readout-gap = зазор
contact-readout-load = глубина

contact-status-measuring = Измерение…
contact-status-measuring-hint = Поверхности читаются одна относительно другой
contact-status-remeasuring = Повторное измерение…
contact-status-remeasuring-hint = Скан переместился, расстояния изменились. Карта читается заново.
contact-status-needs-second = Для чтения контактов нужен второй видимый скан
contact-status-needs-second-hint = Откройте встречный скан или покажите его снова и начните чтение
contact-probe-none = Под указателем нет точки скана; наведите указатель на точку любого скана и нажмите P
contact-status-subject-unusable = Скан, о котором идёт чтение, сейчас нельзя измерить
contact-status-subject-unusable-hint = Покажите его снова или оставьте полигональной сеткой — чтение возобновится
contact-status-antagonist-unusable = Встречный скан, относительно которого идёт измерение, сейчас нельзя измерить
contact-status-antagonist-unusable-hint = Покажите его снова или оставьте полигональной сеткой — чтение возобновится
contact-status-no-overlap = Сканы слишком далеко друг от друга
contact-status-no-overlap-hint = Ни одна из поверхностей не попала в зону чтения. Проверьте, что сканы стоят в окклюзии.
contact-status-no-surface = У одного из сканов нет поверхности для измерения
contact-status-worker-failed = Измерение не завершилось
contact-status-failed-hint = Прочитать заново; если снова не удаётся, пару, возможно, нужно сначала отремонтировать.
contact-retry = Прочитать заново

contact-opened = Чтение контактов на { $label }
contact-closed = Чтение контактов закрыто
help-section-contacts = Окклюзионные контакты
help-hintline-contacts = Правый клик по слою · Показать контакты · ползунок «красный при» перекрашивает карту · Esc закрывает
help-hint-contacts-read-its-occlusal-contacts-against-the-scan-it-bites = Прочитать окклюзионные контакты относительно встречного скана
help-hint-contacts-read-the-contact-depth-under-the-cursor = Прочитать глубину контакта под курсором, на любой из челюстей
help-hint-contacts-move-the-depth-the-ramp-calls-fully-loaded = Сдвинуть глубину, при которой шкала достигает красного
help-hint-contacts-switch-between-marks-only-and-the-whole-approach = Переключить между только отпечатками и всей зоной сближения
help-hint-contacts-close-the-reading-and-take-the-marks-off-both-scans = Закрыть чтение и снять отметки с обоих сканов
help-hint-contacts-pin-the-depth-at-the-pointer = Закрепить или снять глубину контакта в точке под указателем
contact-legend-gap = зазор до { $mm } мм
contact-stats-balance = Площадь по сторонам
contact-stats-balance-hover = Площадь контакта по средней линии: до линии / после линии
layer-menu-contacts-unavailable = Для чтения контактов нужны два видимых полигональных скана — сначала покажите или откройте встречный

contact-details = Подробности
contact-details-hint = Числа и правило «один цвет на контакт»
contact-details-close = Скрыть подробности

load-units-ambiguous = Единицы не подтверждены: формат объявляет метры, а сканеры обычно пишут миллиметры — { $suggestion }
load-units-suggest-meters = размер говорит о метрах, то есть модель примерно в 1000 раз меньше нужного
load-units-suggest-millimeters = размер говорит о миллиметрах — так и прочитано
load-units-unclear = по размеру не определить; проверьте известным измерением

shell-preview-open = Открыть в OccluView
shell-preview-fit-view = Вписать в окно
shell-preview-wireframe = Каркас

## Two-scene workspace and layer transfer.
workspace-scene-name = Сцена { $number }
workspace-scenes = Сцены
workspace-scene-new = Создать новую сцену
workspace-two-views = Два вида
workspace-fullscreen = Показать только эту сцену
workspace-divider = Ширина сцен
workspace-drop-title = Выберите сцену
workspace-drop-description = Куда добавить эти файлы?
workspace-cancel = Отмена
workspace-close = Закрыть сцену
workspace-close-title = Несохранённые изменения
workspace-close-question = Сохранить изменения в { $scenes }?
workspace-close-detail =
    Без сохранения правки пропадут.
    Перед сохранением дождитесь завершения текущих правок. При отказе от сохранения изменения будут потеряны.
workspace-discard-close = Закрыть без сохранения
workspace-two-scene-limit = В рабочей области можно открыть две сцены.
layers-row-drag-hint = Нажмите, чтобы сфокусировать слой; перетащите его в другую сцену
workspace-layer-move-new-scene = Перенести слой в новую сцену
workspace-layer-move-scene = Перенести слой в { $scene }

help-workspace-switch = Переключить активную сцену
help-workspace-drag = Перенести слой в другую сцену или создать сцену у левого или правого края
help-workspace-divider = Изменить ширину сцен; Home возвращает равную ширину

workspace-wait-edit = Сначала завершите или отмените редактирование в обеих сценах.
workspace-wait-load = Дождитесь окончания загрузки сцен.
workspace-wait-gesture = Сначала завершите действие мышью.
workspace-history-order = Сначала отмените более поздние изменения в другой сцене.
workspace-history-budget = Для этого действия не хватает места в истории отмены.
workspace-stale-target = Сцена или слой больше недоступны.
workspace-close-dialog = Сначала закройте открытый диалог.
workspace-import-cancelled = Ожидающие загрузки отменены: их сцена закрыта.

## Align fit outcome messages.
align-fit-outdated =
    Сканы изменились
    Сканы изменились, пока шло сопоставление
    запустите его ещё раз
align-fit-unsure =
    Совмещение неуверенное
    проверьте его по теплокарте
align-input-nonfinite =
    Неверное значение
    Недопустимое число: { $field }, позиция { $index }.

layer-units-unverified = Единицы не подтверждены
layer-units-use-mm = Подтвердить миллиметры (сохранить масштаб)
layer-units-use-meters = Подтвердить метры (масштаб ×1000)
layer-units-confirmed = Единицы слоя подтверждены. Отмена возвращает прежнюю интерпретацию.
measure-units-unverified = Единицы не подтверждены: проверьте отмеченный слой перед использованием измерений.
layer-units-source-scope = Применяется ко всем частям этого источника в текущей сцене. В других сценах решение по единицам сохраняется отдельно.
load-units-multiple = Единицы нескольких слоёв не подтверждены. Проверьте меню каждого отмеченного слоя.
load-material-color-ignored = Цвет материала из OBJ не показан; скан сохраняет собственные цвета

## Startup notices, transfer and export diagnostics.

startup-failure-heading = Сбой запуска
startup-fatal-title = OccluView не удалось запустить
startup-fatal-heading = OccluView не удалось продолжить работу.
startup-fatal-report-saved = Отчёт о сбое сохранён в:
startup-fatal-report-none = Не удалось записать отчёт о сбое.
startup-diagnostics-title = Диагностика графики OccluView
startup-diagnostics-saved = Диагностика графики сохранена как:
startup-diagnostics-none = Не удалось записать отчёт о диагностике.
startup-diagnostic-report-label = Отчёт о диагностике:
startup-native-path-peer-unsupported = Запущенная копия OccluView не может принять нативные пути к файлам. Закройте её и снова откройте обновлённую копию.
startup-native-path-handoff-unconfirmed = OccluView не подтвердила запрос нативных путей к файлам. Возможно, он уже в очереди; проверьте запущенную копию, прежде чем закрывать её и снова открывать обновлённую копию.
crash-report-title = Отчёт о сбое OccluView
crash-report-version-label = версия
crash-report-thread-label = поток
crash-report-location-label = расположение
crash-report-non-string-payload = аварийное сообщение не является строкой
crash-report-unknown-location = расположение неизвестно
crash-report-unnamed-thread = без имени

load-error-open-failed = Не удалось открыть
load-error-add-failed = Не удалось добавить
detail-files-label = Файлы:
detail-error-label = Ошибка:
detail-layer-label = Слой:
detail-path-label = Путь:
load-format-reader-failed = ошибка чтения формата
load-loader-start-failed-heading = Не удалось запустить поток загрузки
load-scene-start-failed-heading = Не удалось запустить сцену
load-loader-stopped = загрузчик сцен остановился до возврата результата
edit-apply-failed-details-heading = Не удалось применить правку выбранных слоёв
repair-edit-failed-details-heading = Не удалось изменить слой

mesh-export-failed-details-heading = Не удалось экспортировать слой
mesh-export-unsupported-format-none = неподдерживаемый формат экспорта; выберите файл с расширением .ply, .stl или .obj
mesh-export-unsupported-format = неподдерживаемый формат экспорта .{ $extension }; используйте .ply, .stl или .obj
mesh-export-invalid-action = экспорт слоя получил действие, не являющееся экспортом
mesh-export-layer-unavailable = слой { $index } больше недоступен
mesh-export-identity-changed = идентификатор слоя изменился перед экспортом
export-units-unconfirmed = единицы отмеченного слоя не подтверждены, поэтому его размер неизвестен. Подтвердите миллиметры или метры в меню этого слоя и сохраните снова
dialog-filter-stl-mesh = Сетка STL
dialog-filter-ply-mesh = Сетка PLY
dialog-filter-obj-mesh = Сетка OBJ
export-scene-error-mixed = экспорт сцены не может объединять треугольные сетки и облака точек; экспортируйте эти слои по отдельности
export-scene-error-too-many-vertices = в объединённой сцене слишком много вершин для одной сетки
export-scene-error-invalid = объединённая сцена не прошла проверку сетки
export-scene-failed-details-heading = Не удалось сохранить сцену
export-layers-failed-summary = { $failed ->
    [one] Не удалось экспортировать { $failed } слой
    [few] Не удалось экспортировать { $failed } слоя
    [many] Не удалось экспортировать { $failed } слоёв
   *[other] Не удалось экспортировать { $failed } слоёв
}
export-layers-failed-details-heading = Не удалось выполнить пакетный экспорт слоёв
export-too-many-collisions = слишком много одновременных совпадений имён при экспорте

workspace-scene-fallback = Сцена
workspace-scene-create-failed = Не удалось создать сцену: { $detail }
workspace-scene-separate-viewport = Новой сцене нужна отдельная область просмотра.
workspace-transfer-same-scene = Выберите другую сцену для слоя.
workspace-transfer-viewport-in-use = Эта область просмотра уже используется.
workspace-transfer-scene-id-in-use = Этот идентификатор сцены уже используется.
workspace-transfer-commit-failed = Не удалось зафиксировать историю переноса ({ $detail }); откат: { $rollback }
workspace-transfer-rollback-complete = завершён
workspace-transfer-empty = Выберите хотя бы один слой для переноса.
workspace-transfer-source-closed = Исходная сцена больше не открыта.
workspace-transfer-destination-closed = Целевая сцена больше не открыта.
workspace-transfer-self = Сцена не может принять собственный слой.
workspace-transfer-layer-changed-scenes = Слой сменил сцену до применения истории переноса.
workspace-transfer-already-in-destination = Перенесённый слой уже существует в целевой сцене.
workspace-transfer-source-layer-gone = Исходный слой исчез во время переноса.
workspace-transfer-payload-missing-layer = В данных переноса потерян выбранный слой.
workspace-transfer-layer-not-in-destination = Перенесённого слоя больше нет в целевой сцене.
workspace-transfer-already-in-source = Перенесённый слой уже существует в исходной сцене.
workspace-transfer-destination-layer-gone = Целевой слой исчез при откате.
workspace-transfer-source-empty = В исходной сцене нет слоёв для переноса.
workspace-transfer-duplicate-layer = Слой выбран более одного раза.
workspace-transfer-layer-missing = Одного из выбранных слоёв больше нет в исходной сцене.
workspace-transfer-destination-contains-layer = В целевой сцене уже есть один из выбранных слоёв.
workspace-transfer-destination-metadata-missing = Метаданные созданной целевой сцены недоступны.
workspace-transfer-restore-failed = Не удалось восстановить целевую сцену: { $detail }
workspace-transfer-history-changed = Запись истории переноса изменилась во время навигации.
workspace-transfer-rekey-failed = { $detail }; откат: { $rollback }

render-failed-details-heading = Отрисовка не удалась
gpu-failed-details-heading = необработанная ошибка wgpu

update-check-worker-stopped = Процесс проверки обновлений неожиданно остановился.
update-download-worker-stopped = Процесс загрузки обновления неожиданно остановился.
update-no-download-dir = Нет приватного каталога для загрузки.
update-download-start-failed = Не удалось запустить загрузку обновления: { $detail }
