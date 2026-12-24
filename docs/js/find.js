// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

// Search and state filter of the lists of features and rules.
{
  const field = document.querySelector("#find");
  const buttons = [...document.querySelectorAll(".find button")];
  const items = [...document.querySelectorAll(".group article, .group tbody tr")];
  const groups = [...document.querySelectorAll(".group")];
  const none = document.querySelector("#none");
  const plain = (text) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  const texts = new Map(items.map((it) => {
    const title = it.closest(".group").querySelector("h2").textContent;
    return [it, plain(`${title} ${it.textContent}`)];
  }));
  let state = "";

  const look = () => {
    const words = plain(field.value).split(/\s+/).filter(Boolean);
    for (const it of items) {
      const fits = !state || it.querySelector(`.s.${state}`);
      it.hidden = !fits || !words.every((word) => texts.get(it).includes(word));
    }
    for (const group of groups) group.hidden = !group.querySelector("article:not([hidden]), tbody tr:not([hidden])");
    none.hidden = groups.some((group) => !group.hidden);
  };

  field.addEventListener("input", look);
  for (const button of buttons) button.addEventListener("click", () => {
    state = button.dataset.state;
    for (const it of buttons) it.setAttribute("aria-pressed", it === button);
    look();
  });
  // On phones each cell says what it is.
  for (const table of document.querySelectorAll(".stack")) {
    const heads = [...table.tHead.rows[0].cells].map((cell) => cell.textContent);
    for (const row of table.tBodies[0].rows) [...row.cells].forEach((cell, n) => { if (n) cell.dataset.l = heads[n]; });
  }
}
