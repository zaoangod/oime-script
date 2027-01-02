(function () {
  // 1. Theme toggle
  const root = document.documentElement;
  const themeButton = document.getElementById('themeButton');
  const themeLabel = document.getElementById('themeLabel');

  function applyTheme(mode) {
    root.setAttribute('data-theme', mode);
    themeLabel.textContent = mode === 'dark' ? '浅色' : '深色';
  }

  let themePreference = null;
  try {
    themePreference = localStorage.getItem('oime-doc-theme');
  } catch {
    // 读取失败时跟随系统主题。
  }
  const isDarkModeDefault = window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches;
  applyTheme(themePreference || (isDarkModeDefault ? 'dark' : 'light'));

  themeButton.addEventListener('click', () => {
    const next = root.getAttribute('data-theme') === 'dark' ? 'light' : 'dark';
    applyTheme(next);
    try {
      localStorage.setItem('oime-doc-theme', next);
    } catch {
      // 无法保存偏好时，当前页面仍使用所选主题。
    }
  });

  // 2. Mobile sidebar drawer
  const sidebar = document.getElementById('sidebar');
  const backdrop = document.getElementById('backdrop');
  const menuButton = document.getElementById('menuButton');

  function setDrawer(open) {
    sidebar.classList.toggle('open', open);
    backdrop.classList.toggle('open', open);
    menuButton.setAttribute('aria-expanded', open ? 'true' : 'false');
    menuButton.textContent = open ? '✕' : '☰';
  }

  function closeDrawer() {
    setDrawer(false);
  }

  menuButton.setAttribute('aria-expanded', 'false');
  menuButton.addEventListener('click', () => {
    setDrawer(!sidebar.classList.contains('open'));
  });
  backdrop.addEventListener('click', closeDrawer);
  sidebar.querySelectorAll('a').forEach((link) => link.addEventListener('click', closeDrawer));

  // 3. oime-script & EBNF lightweight syntax highlighter
  const KEYWORD_SET = new Set([
    'null', 'true', 'false', 'fn', 'if', 'else', 'while', 'for', 'in',
    'break', 'continue', 'return', 'export', 'import', 'as'
  ]);
  const BUILTIN_SET = new Set(['length', 'to_string', 'type', 'assert', 'list', 'map', 'string', 'math']);

  function escapeHtml(text) {
    return text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  }

  function highlightOime(source) {
    let output = '';
    let cursor = 0;
    const length = source.length;
    while (cursor < length) {
      const character = source[cursor];
      // Comment
      if (character === '#') {
        let stopIndex = cursor;
        while (stopIndex < length && source[stopIndex] !== '\n') stopIndex++;
        const text = source.slice(cursor, stopIndex);
        const className = text.startsWith('# =>') ? 'token-result' : 'token-comment';
        output += '<span class="' + className + '">' + escapeHtml(text) + '</span>';
        cursor = stopIndex;
        continue;
      }
      // String
      if (character === '\'' || character === '"') {
        let stopIndex = cursor + 1;
        while (stopIndex < length && source[stopIndex] !== character && source[stopIndex] !== '\n') {
          if (source[stopIndex] === '\\' && stopIndex + 1 < length) stopIndex += 2;
          else stopIndex++;
        }
        if (stopIndex < length && source[stopIndex] === character) stopIndex++;
        output += '<span class="token-string">' + escapeHtml(source.slice(cursor, stopIndex)) + '</span>';
        cursor = stopIndex;
        continue;
      }
      // Pipe or placeholder
      if (character === '|' && source[cursor + 1] === '>') {
        output += '<span class="token-pipe">|&gt;</span>';
        cursor += 2;
        continue;
      }
      if (character === '$') {
        output += '<span class="token-pipe">$</span>';
        cursor += 1;
        continue;
      }
      // Multi-char operators
      if (source.startsWith('..=', cursor) || source.startsWith('..', cursor) ||
          source.startsWith('&&', cursor) || source.startsWith('||', cursor) || source.startsWith('??', cursor) ||
          source.startsWith('=>', cursor) || source.startsWith('==', cursor) ||
          source.startsWith('!=', cursor) || source.startsWith('<=', cursor) ||
          source.startsWith('>=', cursor) || source.startsWith('+=', cursor) ||
          source.startsWith('-=', cursor) || source.startsWith('*=', cursor) ||
          source.startsWith('/=', cursor) || source.startsWith('%=', cursor)) {
        const operatorLength = source.startsWith('..=', cursor) || source.startsWith('??=', cursor) ? 3 : 2;
        output += '<span class="token-operator">' + escapeHtml(source.slice(cursor, cursor + operatorLength)) + '</span>';
        cursor += operatorLength;
        continue;
      }
      if (character === '!' || character === '?' || character === ':') {
        output += '<span class="token-operator">' + character + '</span>';
        cursor++;
        continue;
      }
      // Number
      if (character >= '0' && character <= '9') {
        let stopIndex = cursor;
        while (stopIndex < length && source[stopIndex] >= '0' && source[stopIndex] <= '9') stopIndex++;
        if (source[stopIndex] === '.' && source[stopIndex + 1] >= '0' && source[stopIndex + 1] <= '9') {
          stopIndex++;
          while (stopIndex < length && source[stopIndex] >= '0' && source[stopIndex] <= '9') stopIndex++;
        }
        output += '<span class="token-number">' + escapeHtml(source.slice(cursor, stopIndex)) + '</span>';
        cursor = stopIndex;
        continue;
      }
      // Identifier / keyword
      if (character === '_' || /\p{L}/u.test(character)) {
        let stopIndex = cursor + 1;
        while (stopIndex < length && (source[stopIndex] === '_' || /[\p{L}\p{N}]/u.test(source[stopIndex]))) stopIndex++;
        const word = source.slice(cursor, stopIndex);
        if (KEYWORD_SET.has(word)) {
          output += '<span class="token-keyword">' + escapeHtml(word) + '</span>';
        } else if (BUILTIN_SET.has(word)) {
          output += '<span class="token-function">' + escapeHtml(word) + '</span>';
        } else {
          output += escapeHtml(word);
        }
        cursor = stopIndex;
        continue;
      }
      output += escapeHtml(character);
      cursor++;
    }
    return output;
  }

  function highlightEbnf(source) {
    const TERMINAL_SET = new Set(['IDENT', 'INT', 'FLOAT', 'STRING']);
    return source.split('\n').map((line) => {
      let output = '';
      let cursor = 0;
      const length = line.length;
      // Leading rule name
      const ruleMatch = line.match(/^([a-z_]+)(\s*=)/);
      if (ruleMatch) {
        output += '<span class="token-function">' + escapeHtml(ruleMatch[1]) + '</span>' +
          '<span class="token-operator">' + escapeHtml(ruleMatch[2]) + '</span>';
        cursor = ruleMatch[0].length;
      }
      while (cursor < length) {
        if (line.startsWith('(*', cursor)) {
          const end = line.indexOf('*)', cursor + 2);
          const stop = end === -1 ? length : end + 2;
          output += '<span class="token-comment">' + escapeHtml(line.slice(cursor, stop)) + '</span>';
          cursor = stop;
          continue;
        }
        if (line[cursor] === '"') {
          let stopIndex = cursor + 1;
          while (stopIndex < length && line[stopIndex] !== '"') stopIndex++;
          if (stopIndex < length) stopIndex++;
          output += '<span class="token-string">' + escapeHtml(line.slice(cursor, stopIndex)) + '</span>';
          cursor = stopIndex;
          continue;
        }
        if (/[A-Z]/.test(line[cursor])) {
          let stopIndex = cursor + 1;
          while (stopIndex < length && /[A-Z_]/.test(line[stopIndex])) stopIndex++;
          const word = line.slice(cursor, stopIndex);
          output += TERMINAL_SET.has(word)
            ? '<span class="token-number">' + escapeHtml(word) + '</span>'
            : escapeHtml(word);
          cursor = stopIndex;
          continue;
        }
        output += escapeHtml(line[cursor]);
        cursor++;
      }
      return output;
    }).join('\n');
  }

  document.querySelectorAll('code.lang-oime').forEach((element) => {
    element.innerHTML = highlightOime(element.textContent);
  });

  document.querySelectorAll('code.lang-ebnf').forEach((element) => {
    element.innerHTML = highlightEbnf(element.textContent);
  });

  // 窄屏的列名取自原表头，不向复制内容和搜索索引插入重复文本。
  document.querySelectorAll('.table-wrap table').forEach((table) => {
    const header = table.tHead?.rows[0]?.cells;
    if (!header || !table.tBodies.length) return;
    for (const row of table.tBodies[0].rows) {
      if (row.cells.length !== header.length) return;
      for (const cell of row.cells) {
        cell.dataset.label = header[cell.cellIndex].textContent;
      }
    }
    table.classList.add('stackable');
  });

  document.querySelectorAll('.standard td:first-child code, .embedding #sec-1 td:nth-child(2) code').forEach((code) => {
    const signature = code.textContent;
    const index = signature.indexOf('(');
    if (index < 0) return;
    const name = document.createElement('span');
    name.className = 'function-name';
    name.textContent = signature.slice(0, index);
    code.replaceChildren(name, '(', document.createElement('wbr'), signature.slice(index + 1));
  });

  // 4. Scroll spy for sidebar TOC
  const tocLinkList = Array.from(document.querySelectorAll('.toc-link'));
  const targetList = tocLinkList
    .map((link) => {
      const id = link.getAttribute('href').slice(1);
      return { link, element: document.getElementById(id) };
    })
    .filter((item) => item.element);

  function updateActiveToc() {
    const scrollPosition = window.scrollY + 110;
    let current = targetList[0];
    for (const item of targetList) {
      if (item.element.offsetTop <= scrollPosition) current = item;
    }
    const atBottom = window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 4;
    if (atBottom && targetList.length) {
      current = targetList[targetList.length - 1];
    }
    tocLinkList.forEach((link) => link.classList.remove('active'));
    if (current) current.link.classList.add('active');
  }

  window.addEventListener('scroll', updateActiveToc, { passive: true });
  updateActiveToc();

  // 5. Instant search across sections & API rows
  const searchInput = document.getElementById('searchInput');
  const resultPanel = document.getElementById('searchResultPanel');
  const searchIndex = [];

  function cleanNodeText(node) {
    const clone = node.cloneNode(true);
    clone.querySelectorAll('thead, h2, h3').forEach((node) => node.remove());
    return clone.textContent.replace(/\s+/g, ' ').trim();
  }

  function collectSignatureText(nodeList) {
    if (!document.body.classList.contains('standard')) return '';
    const list = [];
    nodeList.forEach((node) => {
      node.querySelectorAll('tbody tr td:first-child code').forEach((codeElement) => {
        list.push(codeElement.textContent.trim());
      });
    });
    return list.join(' ');
  }

  document.querySelectorAll('section.doc-section, section.doc-section h3[id]').forEach((element) => {
    if (element.tagName === 'H3') {
      const siblingList = [];
      let next = element.nextElementSibling;
      while (next && next.tagName !== 'H3') {
        siblingList.push(next);
        next = next.nextElementSibling;
      }
      const body = siblingList.map(cleanNodeText).join(' ').replace(/\s+/g, ' ').trim();
      const parent = element.closest('section.doc-section');
      searchIndex.push({
        id: element.id,
        parentId: parent ? parent.id : null,
        title: element.textContent.trim(),
        signatureText: collectSignatureText(siblingList),
        text: body
      });
    } else {
      const heading = element.querySelector('h2');
      const introNodeList = [];
      let child = element.firstElementChild;
      while (child && child.tagName !== 'H3') {
        if (child.tagName !== 'H2') introNodeList.push(child);
        child = child.nextElementSibling;
      }
      searchIndex.push({
        id: element.id,
        parentId: null,
        title: heading ? heading.textContent.trim() : element.id,
        signatureText: collectSignatureText([element]),
        text: cleanNodeText(element),
        intro: introNodeList.map(cleanNodeText).join(' ').replace(/\s+/g, ' ').trim()
      });
    }
  });

  function highlightMatch(text, queryLower) {
    const lower = text.toLowerCase();
    const matchIndex = lower.indexOf(queryLower);
    if (matchIndex === -1) return escapeHtml(text);
    return escapeHtml(text.slice(0, matchIndex)) +
      '<mark class="search-highlight">' + escapeHtml(text.slice(matchIndex, matchIndex + queryLower.length)) + '</mark>' +
      escapeHtml(text.slice(matchIndex + queryLower.length));
  }

  let activeIndex = -1;

  function renderSearch(query) {
    const queryText = query.trim().toLowerCase();
    if (!queryText) {
      resultPanel.classList.remove('open');
      resultPanel.innerHTML = '';
      activeIndex = -1;
      return;
    }
    const candidateList = searchIndex
      .map((entry) => {
        const titleHit = entry.title.toLowerCase().includes(queryText);
        const signatureHit = entry.signatureText.toLowerCase().includes(queryText);
        const textHit = entry.text.toLowerCase().includes(queryText);
        if (!titleHit && !signatureHit && !textHit) return null;
        const rank = titleHit ? 0 : signatureHit ? 1 : 2;
        return { entry, titleHit, rank };
      })
      .filter(Boolean);

    const parentIdSet = new Set(
      candidateList.map((result) => result.entry.parentId).filter(Boolean)
    );
    const matchList = candidateList
      .filter((result) => !(result.entry.parentId === null && !result.titleHit && parentIdSet.has(result.entry.id)))
      .sort((left, right) => left.rank - right.rank)
      .slice(0, 6)
      .map((result) => result.entry);

    if (matchList.length === 0) {
      resultPanel.innerHTML = '<div class="search-empty">未找到匹配内容</div>';
      resultPanel.classList.add('open');
      activeIndex = -1;
      return;
    }

    resultPanel.innerHTML = matchList.map((match, itemIndex) => {
      const source = (match.intro && match.intro.toLowerCase().includes(queryText)) ? match.intro : (match.text || match.title);
      const position = source.toLowerCase().indexOf(queryText);
      const start = position > 0 ? Math.max(0, position - 22) : 0;
      let rawSlice = source.slice(start, start + 74);
      if (start > 0) {
        rawSlice = rawSlice.replace(/^[^a-zA-Z0-9\u4e00-\u9fa5_$|]+/, '');
      }
      const snippet = (start > 0 ? '…' : '') + rawSlice;
      return '<a class="search-item' + (itemIndex === 0 ? ' active' : '') + '" href="#' + match.id + '">' +
        '<span class="search-item-title">' + highlightMatch(match.title, queryText) + '</span>' +
        '<span class="search-item-snippet">' + highlightMatch(snippet, queryText) + '</span>' +
        '</a>';
    }).join('');
    resultPanel.classList.add('open');
    activeIndex = 0;

    resultPanel.querySelectorAll('.search-item').forEach((item) => {
      item.addEventListener('click', () => {
        resultPanel.classList.remove('open');
        searchInput.blur();
      });
    });
  }

  searchInput.addEventListener('input', (event) => renderSearch(event.target.value));
  searchInput.addEventListener('focus', (event) => renderSearch(event.target.value));
  searchInput.addEventListener('keydown', (event) => {
    const itemList = resultPanel.querySelectorAll('.search-item');
    if (!itemList.length) return;
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      activeIndex = (activeIndex + 1) % itemList.length;
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      activeIndex = (activeIndex - 1 + itemList.length) % itemList.length;
    } else if (event.key === 'Enter' && activeIndex >= 0) {
      event.preventDefault();
      itemList[activeIndex].click();
      return;
    } else if (event.key === 'Escape') {
      resultPanel.classList.remove('open');
      searchInput.blur();
      return;
    } else {
      return;
    }
    itemList.forEach((element, itemIndex) => element.classList.toggle('active', itemIndex === activeIndex));
  });

  document.addEventListener('click', (event) => {
    if (!event.target.closest('.search-box')) resultPanel.classList.remove('open');
  });
})();
