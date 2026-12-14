"use strict";

// Exercise the CLI, writer and review modules at the supplied paths. In a
// release build all three come from the freshly extracted archive.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const withCheckout = require("../examples/review/disposable.cjs");
const [, , cli, editor, modules] = process.argv;
assert(cli && editor && modules, "Usage: node scripts/writer-smoke.cjs SASH_EXE WRITER_EXE REVIEW_DIR");
const nativeEditor = fs.realpathSync.native(editor);
const start = require(path.join(fs.realpathSync.native(modules),"session.cjs"));

function sample(guide, exe) {
  const commands = guide.split("`").filter(s => s.startsWith(exe+" "));
  assert.equal(commands.length,1);
  // No shell, substitutions or argument parsing beyond these fixed examples.
  return commands[0].split(" ").slice(1);
}

async function check() {
  for (const lang of ["en","zh"]) {
    withCheckout(({cwd,run,sash}) => {
      const a = "config/a.cfg", b = "config/legacy/b.cfg";
      const p = name => path.join(cwd,name);
      const read = name => fs.readFileSync(p(name));
      fs.mkdirSync(p("config/legacy"),{recursive:true});
      fs.writeFileSync(p(a),"already staged");
      run("git",["-c","core.autocrlf=false","add","--",a]);
      const index = read(".git/index");
      fs.writeFileSync(p(a),"OLD\r\n# OLD\r\n");
      const gbk = word => Buffer.concat([Buffer.from([0xc2,0xa9]),Buffer.from("="+word+"\r\n")]);
      fs.writeFileSync(p(b),gbk("OLD"));
      const guide = run(sash,["guide","--agent","writer","--lang",lang]);
      const result = JSON.parse(run(sash,sample(guide,"sash.exe")));
      assert.equal(result.kind,"brief_review");
      assert.equal(result.verdict,"observed");
      assert.deepEqual(result.issues,[]);
      assert.deepEqual(result.query.encoding_paths,["config/legacy=gbk"]);
      assert.equal(result.complete,true);
      assert.equal(result.boundary,"git_root");
      assert.deepEqual(result.counts,[3,0]);
      assert.ok(result.baseline.exact_ready && result.baseline.index_ready && result.baseline.keep_on_verify);
      assert.deepEqual(result.review.files,[
        {path:a,encoding:"utf-8",count:2,rows:[[1,[1],"OLD"],[2,[3],"# OLD"]]},
        {path:b,encoding:"gbk",count:1,rows:[[1,[3],"漏=OLD"]]},
      ]);
      const args = sample(guide,"sash-edit.exe");
      assert.deepEqual(args,["ID","--replace","OLD","NEW","working","2","--keep-line",a+":2","--write",a,b]);
      assert.match(result.id,/^R[A-Za-z0-9]{24}$/);
      args[0] = result.id;
      const receipt = JSON.parse(run(nativeEditor,args));
      assert.match(receipt.id,/^R[A-Za-z0-9]{24}$/);
      assert.notEqual(receipt.id,result.id);
      assert.deepEqual(receipt,{
        schema_version:1,kind:"edit_receipt",verdict:"passed",baseline_id:result.id,id:receipt.id,
        scope:"working",checked_files:2,edits:2,counts:[1,2],index_entries:"passed",
        changed:[a,b],remaining:[{path:a,positions:[[2,3]]}],
      });
      assert.equal(read(a).toString(),"NEW\r\n# OLD\r\n");
      assert.deepEqual(read(b),gbk("NEW"));
      assert.deepEqual(read(".git/index"),index);
    });
  }
  console.log("PASS bilingual writer guide and short verified receipt");

  await withCheckout(async ({cwd,env,sash,run}) => {
    const file = "费用.ini";
    const name = path.join(cwd,file);
    fs.writeFileSync(name,"OLD");
    run("git",["-c","core.autocrlf=false","add","--",file]);
    const index = fs.readFileSync(path.join(cwd,".git/index"));
    const form = {old:"OLD",new:"OLD2",scope:"tracked",paths:[file]};
    const host = {cwd,env,sash,nativeEditor,matchPolicy:"replaceOnce"};
    const declined = await start({...host,approve:()=>false},form);
    const choice = id => ({id,expect:1,write:[1],keep:[]});
    await assert.rejects(declined.request(choice(JSON.parse(declined.text).id)),/not approved/);
    assert.equal(fs.readFileSync(name,"utf8"),"OLD");
    const remaining = [{path:file,line:1,column:1}];
    let approvals = 0;
    const receipt = await start.propose({...host,chooseAndApprove(text) {
      approvals++;
      const {review,invocation} = JSON.parse(text);
      assert.deepEqual(review.files,[{file:1,path:file,encoding:"utf-8",hits:[[1,1,"OLD"]]}]);
      assert.equal(invocation.program,nativeEditor);
      assert.deepEqual(invocation.search,form);
      assert.equal(invocation.matchPolicy,"replaceOnce");
      assert.deepEqual(invocation.expectedRemaining,remaining);
      assert.deepEqual(invocation.argv,[review.id,"--old","OLD","--new","OLD2","--scope","tracked",
        "--expect","1","--receipt","--write",file]);
      return choice(review.id);
    }},form,{all:true});
    assert.equal(approvals,1);
    assert.deepEqual(receipt.remaining,remaining);
    assert.deepEqual(receipt.changed,[file]);
    assert.equal(receipt.indexSame,true);
    assert.equal(fs.readFileSync(name,"utf8"),"OLD2");
    assert.deepEqual(fs.readFileSync(path.join(cwd,".git/index")),index);
  });
  console.log("PASS trusted session refusal and approved single pass with the Windows writer");
}

check().catch(error => {console.error(error); process.exitCode=1;});
