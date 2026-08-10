import { invoke } from "@tauri-apps/api/core";

const profilesEl = document.getElementById("profiles");
const loginBtn = document.getElementById("login-btn");
const accountName = document.getElementById("account-name");
const modal = document.getElementById("login-modal");
const userCodeEl = document.getElementById("user-code");
const verifLink = document.getElementById("verif-link");
const logPanel = document.getElementById("log-panel");
const logContent = document.getElementById("log-content");

let loggedIn = false;

function log(msg) {
  logPanel.classList.remove("hidden");
  logContent.textContent += msg + "\n";
  logContent.scrollTop = logContent.scrollHeight;
}

async function loadProfiles() {
  const profiles = await invoke("get_profiles");
  profilesEl.innerHTML = "";
  for (const p of profiles) {
    const card = document.createElement("div");
    card.className = "profile-card";
    card.innerHTML = `
      <span class="tag">${p.mc_version} · ${p.loader}</span>
      <h3>${p.name}</h3>
      <p>${p.description}</p>
      <div class="mods-list">${p.mods.length ? p.mods.map(m => m.display_name).join(", ") : "Sin mods predeterminados aún"}</div>
      <button data-id="${p.id}">Jugar</button>
    `;
    card.querySelector("button").addEventListener("click", () => launch(p.id));
    profilesEl.appendChild(card);
  }
}

async function launch(profileId) {
  if (!loggedIn) {
    alert("Iniciá sesión primero.");
    return;
  }
  log(`Preparando perfil "${profileId}"... (descarga de assets/mods puede tardar la primera vez)`);
  try {
    await invoke("launch_profile", { profileId });
    log("Minecraft lanzado.");
  } catch (e) {
    log("Error: " + e);
  }
}

loginBtn.addEventListener("click", async () => {
  const { device_code, user_code, verification_uri, interval } = await invoke("login_start");
  userCodeEl.textContent = user_code;
  verifLink.textContent = verification_uri;
  verifLink.href = verification_uri;
  modal.classList.remove("hidden");

  try {
    const account = await invoke("login_poll", { deviceCode: device_code, interval });
    loggedIn = true;
    accountName.textContent = account.username;
    loginBtn.textContent = "Conectado";
  } catch (e) {
    log("Error de login: " + e);
  } finally {
    modal.classList.add("hidden");
  }
});

loadProfiles();
