#!/usr/bin/env node
import { runNative } from '../src/native.mjs';
try { process.exitCode = await runNative(process.argv.slice(2)); }
catch (error) { console.error(`desen: ${error.message}`); process.exitCode = 1; }
