import { createApp } from 'vue';
import './styles/main.css';
import App from './App.vue';
import QuickNote from './QuickNote.vue';
import { initTheme } from './utils/theme';

initTheme();
const isQuick = window.location.hash === '#quick';
createApp(isQuick ? QuickNote : App).mount('#app');
