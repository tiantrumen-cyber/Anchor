// Run from the repository root on Windows. No global installation or user SSH config.
//   npm.cmd install --prefix target/ssh-qa-deps --ignore-scripts --omit=optional --no-audit --no-fund --no-save --no-package-lock ssh2@1.17.0
//   node packaging/test-remote.cjs --smoke  (Windows client + isolated server only)
//   node packaging/test-remote.cjs --cargo  (include the actual Anchor adapter)
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const { spawn, spawnSync } = require('node:child_process');
const assert = require('node:assert/strict');
const root = path.resolve(__dirname, '..');
assert.equal(process.platform, 'win32');
assert.equal(process.cwd().toLowerCase(), root.toLowerCase(), 'Run from the Anchor root');
const mode = process.argv[2];
assert(['--smoke', '--cargo'].includes(mode), 'Pass --smoke or --cargo');
const target = path.join(root, 'target');
assert.equal(fs.realpathSync(target).toLowerCase(),target.toLowerCase());
const {Server, utils} = require(path.join(target, 'ssh-qa-deps/node_modules/ssh2'));
const run = fs.mkdtempSync(path.join(target, 'ssh-loopback-'));
const home = path.join(run, 'remote-home');
const bin = path.join(run, 'bin');
const config = path.join(run, 'config');
const sshdir = path.join(process.env.SystemRoot, 'System32', 'OpenSSH');
const ssh = path.join(sshdir, 'ssh.exe');
const alias = 'anchor-loopback';
for (const dir of [home, bin]) fs.mkdirSync(dir);
Object.assign(process.env, {
  TEMP: run, TMP: run, PYTHONDONTWRITEBYTECODE:'1', PYTHONUTF8:'1',
  ANCHOR_DATA_DIR:path.join(run,'local'), CODEX_HOME:path.join(run,'local-codex'),
  ANCHOR_INBOX:path.join(run,'local-inbox'), ANCHOR_TEST_SSH_CONFIG:config,
  SSH_AUTH_SOCK:'', SSH_ASKPASS_REQUIRE:'never',
});
function sync(exe, args, options={}) {
  const out=spawnSync(exe,args,{cwd:run, encoding:'utf8', windowsHide:true, timeout:30000, ...options});
  if(out.error) throw out.error;
  if(out.status!==0) throw Error(path.basename(exe)+' failed: '+out.stderr+out.stdout);
  return out.stdout.trim();
}
const python = sync('python.exe',['-I','-B','-X','utf8','-c','import sys;print(sys.executable)']);

// An actual executable is needed for CreateProcess(['herdr','pane','list']).
// The remote child's PATH contains only this folder, never the user's Herdr.
const fake = path.join(bin,'herdr.cs');
fs.writeFileSync(fake, String.raw`using System;
using System.IO;
class Fixture {
 static int Main(string[] a) {
    var f=Path.Combine(Path.GetTempPath(),"marker.txt");
    if(a.Length==4 && a[0]=="agent" && a[1]=="prompt" && a[2]=="w2:p2"){
      var token=System.Text.RegularExpressions.Regex.Match(a[3],"[a-f0-9]{32}").Value;
      if(token.Length!=32 || !a[3].Contains("test-subject") || File.Exists(f)) return 98;
      File.WriteAllText(f,token);
      return 0;
    }
    if(a.Length>=3 && a[0]=="pane" && a[1]=="read" && a[2]=="w2:p2"){
      if (!File.Exists(f+".retry")) { File.WriteAllText(f+".retry","1"); return 92; }
      var token=File.ReadAllText(f);
      Console.WriteLine("private\nANCHOR_BEGIN_"+token+"\npatch ready\nANCHOR_END_"+token+"\nprivate");
      return 0;
    }
    if (a.Length!=2 || a[0]!="pane" || a[1]!="list") return 99; System.Console.WriteLine(@"{""result"":{""panes"":[{""pane_id"":""w2:p2"",""terminal_id"":""term1"",""terminal_title_stripped"":""Build Panel"",""agent"":""codex"",""agent_status"":""idle"",""workspace_id"":""w2""}]}}"); return 0; } }`);
sync(path.join(process.env.SystemRoot,'Microsoft.NET/Framework64/v4.0.30319/csc.exe'),
  ['/nologo','/noconfig','/r:System.dll','/out:'+path.join(bin,'herdr.exe'),fake]);
const remoteEnv = {
  HOME:home, USERPROFILE:home, HERDR_PANE_ID:'w2:p2', CODEX_THREAD_ID:'fixture-thread', PATH:bin, TEMP:run, TMP:run,
  SystemRoot:process.env.SystemRoot, WINDIR:process.env.SystemRoot,
  PYTHONUTF8:'1', PYTHONDONTWRITEBYTECODE:'1', PYTHONIOENCODING:'utf-8',
  PATHEXT:'.EXE', COMSPEC:path.join(process.env.SystemRoot,'System32/cmd.exe')
};
const keyfile=path.join(run,'identity');
const hostfile=path.join(run,'host');
const known=path.join(run,'known_hosts');
const sshPath=file=>file.replaceAll('\\','/');
let server;
const peers=new Set();
const children=new Set();
let requests=0;
function serve(client){
  peers.add(client);
  client.on('close',()=>peers.delete(client));
  client.on('error',()=>{});
  client.on('authentication',auth=>{
    if(auth.username==='fixture' && auth.method==='publickey' &&
       auth.key.data.equals(clientKey.getPublicSSH()) &&
       (!auth.signature || clientKey.verify(auth.blob,auth.signature,auth.hashAlgo)===true)){
      auth.accept();
    }else auth.reject(['publickey']);
  });
  client.on('ready',()=>client.on('session',accept=>{
    const session=accept();
    session.on('exec',(open,reject,info)=>{
      if(info.command!=='python3 -') return reject();
      const channel=open();
      requests++;
      const child=spawn(python,['-I','-B','-X','utf8','-'],
        {cwd:home,env:remoteEnv,windowsHide:true,timeout:15000});
      children.add(child);
      child.stdin.on('error',()=>{});
      channel.on('error',()=>child.kill());
      channel.pipe(child.stdin);
      child.stdout.pipe(channel,{end:false});
      child.stderr.pipe(channel.stderr,{end:false});
      child.on('close',code=>{
        children.delete(child);
        if(!channel.destroyed){channel.exit(code??1);channel.end();}
      });
    });
  }));
}
function execute(exe,args,input){
  return new Promise((resolve,reject)=>{
    const child=spawn(exe,args,{cwd:root,windowsHide:true,stdio:['pipe','pipe','inherit']});
    children.add(child);
    let out='';
    child.stdout.setEncoding('utf8');
    child.stdout.on('data',s=>{out+=s;if(!input)process.stdout.write(s);});
    child.on('error',reject);
    child.on('close',code=>{
      children.delete(child);
      if(code===0)resolve(out);else reject(Error(path.basename(exe)+' exited '+code));
    });
    child.stdin.on('error',()=>{});
    child.stdin.end(input);
  });
}
let clientKey;
async function main(){
  for(const key of [keyfile,hostfile])sync(path.join(sshdir,'ssh-keygen.exe'),
    ['-q','-t','ed25519','-C','anchor-test','-N','','-f',key]);
  clientKey=utils.parseKey(fs.readFileSync(keyfile+'.pub'));
  server=new Server({hostKeys:[fs.readFileSync(hostfile)],ident:'Anchor-local-test'},serve);
  await new Promise((resolve,reject)=>{
    server.once('error',reject);
    server.listen(0,'127.0.0.1',resolve);
  });
  const port=server.address().port;
  fs.writeFileSync(known,'[127.0.0.1]:'+port+' '+fs.readFileSync(hostfile+'.pub','utf8').trim()+'\n');
  fs.writeFileSync(config,[
    'Host '+alias, '    HostName 127.0.0.1', '    Port '+port, '    User fixture',
    '    IdentityFile "'+sshPath(keyfile)+'"', '    IdentitiesOnly yes','    IdentityAgent none',
    '    GlobalKnownHostsFile none','    UserKnownHostsFile "'+sshPath(known)+'"',
    '    StrictHostKeyChecking yes','    UpdateHostKeys no','    BatchMode yes',
    '    ClearAllForwardings yes','    ForwardAgent no','    ForwardX11 no','    ConnectTimeout 6',
    '    PasswordAuthentication no','    KbdInteractiveAuthentication no','',
  ].join('\n'));
  const stdout=await execute(ssh,['-F',path.toNamespacedPath(config),'-T','--',alias,'python3','-'],
    'from pathlib import Path\nimport json,subprocess\nprint(json.dumps([str(Path.home()),json.loads(subprocess.check_output(["herdr","pane","list"]))]))\n');
  const [reported,listing]=JSON.parse(stdout);
  assert.equal(reported,home);
  assert.equal(listing.result.panes[0].pane_id,'w2:p2');
  console.log('OpenSSH loopback OK (key auth, strict host check, isolated HOME, fixture pane list)');
  if(mode==='--smoke'){
    const helper=fs.readFileSync(path.join(root,'src/remote.py'),'utf8');
    const skill=path.join(root,'plugins/codex/anchor-report');
    const invoke=input=>execute(ssh,['-F',path.toNamespacedPath(config),'-T','--',alias,'python3','-'],input);
    const request=async obj=>JSON.parse(await invoke(helper+"\nmain(json.loads(bytes.fromhex('"+Buffer.from(JSON.stringify(obj)).toString('hex')+"')))\n"));
    assert.equal((await request({op:'list'}))[0].id,'w2:p2');
    const deployment={op:'deploy',skill:fs.readFileSync(path.join(skill,'SKILL.md'),'utf8'),
      report:fs.readFileSync(path.join(skill,'scripts/report.py'),'utf8')};
    assert.equal(await request(deployment),'');
    assert((await request(deployment)).includes('anchor-backups'));
    const runId='ax1-'+'c'.repeat(32);
    await invoke('from pathlib import Path\nimport runpy,sys\nfile=Path.home()/".codex/skills/anchor-report/scripts/report.py"\nsys.argv=[str(file),"--task","1","--run-id","'+runId+'","--seq","1","--phase","started","--summary","测试回报","--next","等待确认"]\nrunpy.run_path(str(file),run_name="__main__")\n');
    const rows=await request({op:'poll',after:{[runId.slice(0,20)]:0}});
    assert.equal(rows.length,1);
    assert.equal(rows[0].summary,'测试回报');
    assert.equal(rows[0].identity.thread,'fixture-thread');
    console.log('Helper OK (list, deploy, backup, deployed report.py, poll)');
  }
  if(mode==='--cargo'){
    await execute('cargo.exe',['test','--locked','--offline','--bin','Anchor','remote_tests::loopback','--','--ignored','--nocapture']);
    assert(requests>=4,'The adapter did not exercise list, deploy and poll');
  }
}
main().catch(err=>{console.error(err.message);process.exitCode=1;}).finally(()=>{
  for(const child of children)child.kill();
  for(const client of peers)client.end();
  if(server)server.close();
  for(const key of [keyfile,hostfile])fs.rmSync(key,{force:true});
});
