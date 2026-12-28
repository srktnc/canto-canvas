// Sample macOS's per-process energy estimate, not whole-machine power.
#include <libproc.h>
#include <sys/resource.h>
#include <stdio.h>
#include <stdlib.h>
int main(int argc,char **argv){
 if(argc!=2)return 1;
 struct rusage_info_v6 usage={0};
 if(proc_pid_rusage(atoi(argv[1]),RUSAGE_INFO_V6,(rusage_info_t *)&usage)!=0)return 2;
 printf("%llu,%llu,%llu\n",(unsigned long long)usage.ri_energy_nj,
  (unsigned long long)usage.ri_instructions,(unsigned long long)usage.ri_cycles);
 return 0;
}
