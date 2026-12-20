#!/usr/bin/env python3
"""
Complete, optimized analysis of all PDFs for oxidize-pdf.
Designed to be used as a custom slash command.
"""

import subprocess
import os
import json
import time
import sys
from concurrent.futures import ThreadPoolExecutor, as_completed
from collections import defaultdict
import signal

def signal_handler(sig, frame):
    print('\n\nAnalysis interrupted by the user.')
    sys.exit(0)

signal.signal(signal.SIGINT, signal_handler)

def analyze_pdf(pdf_path, binary_path):
    """Analyze a single PDF."""
    result = {
        'file': os.path.basename(pdf_path),
        'path': pdf_path,
        'size': os.path.getsize(pdf_path),
        'status': 'unknown',
        'error_type': None,
        'error_message': None,
        'pdf_version': None
    }
    
    try:
        cmd_result = subprocess.run(
            [binary_path, "info", pdf_path],
            capture_output=True,
            text=True,
            timeout=5
        )
        
        if cmd_result.returncode == 0:
            result['status'] = 'success'
            # Extract the PDF version from the output
            for line in cmd_result.stdout.split('\n'):
                if 'PDF Version:' in line:
                    result['pdf_version'] = line.split(':', 1)[1].strip()
        else:
            result['status'] = 'error'
            stderr = cmd_result.stderr.strip()
            result['error_message'] = stderr
            
            # Categorize errors - IMPORTANT ORDER: encryption first
            if 'PDF is encrypted' in stderr or 'Encryption not supported' in stderr:
                result['error_type'] = 'EncryptionNotSupported'
            elif 'Invalid header' in stderr:
                result['error_type'] = 'InvalidHeader'
            elif 'Invalid cross-reference' in stderr or 'xref' in stderr.lower():
                result['error_type'] = 'InvalidXRef'
            elif 'Character encoding' in stderr or 'encoding' in stderr.lower():
                result['error_type'] = 'CharacterEncoding'
            elif 'Circular reference' in stderr:
                result['error_type'] = 'CircularReference'
            elif 'Invalid object reference' in stderr:
                result['error_type'] = 'InvalidObjectReference'
            elif 'Stream error' in stderr:
                result['error_type'] = 'StreamError'
            elif 'Syntax error' in stderr:
                result['error_type'] = 'SyntaxError'
            elif 'File is empty' in stderr:
                result['error_type'] = 'EmptyFile'
            else:
                result['error_type'] = 'Other'
                
    except subprocess.TimeoutExpired:
        result['status'] = 'timeout'
        result['error_type'] = 'Timeout'
        result['error_message'] = 'Timeout after 5 seconds'
    except Exception as e:
        result['status'] = 'exception'
        result['error_type'] = 'Exception'
        result['error_message'] = str(e)
    
    return result

def main():
    print("Complete PDF Analysis - oxidize-pdf")
    print("=" * 40)
    
    # Verify the binary exists
    binary_path = "./target/release/oxidizepdf"
    if not os.path.exists(binary_path):
        print(f"Error: Binary not found at {binary_path}")
        print("Run: cargo build --release")
        return 1
    
    # Get all the PDFs
    fixtures_dir = "tests/fixtures"
    if not os.path.exists(fixtures_dir):
        print(f"Error: Directory {fixtures_dir} not found")
        return 1
    
    pdf_files = []
    for f in os.listdir(fixtures_dir):
        if f.endswith('.pdf'):
            pdf_files.append(os.path.join(fixtures_dir, f))
    
    if not pdf_files:
        print(f"Error: No PDFs found in {fixtures_dir}")
        return 1
    
    pdf_files.sort()  # For consistency
    total_pdfs = len(pdf_files)
    
    print(f"Found {total_pdfs} PDFs to analyze")
    print(f"Processing in groups of 50 with 8 parallel workers...")
    print("Press Ctrl+C to interrupt\n")
    
    # Parallel analysis
    results = []
    start_time = time.time()
    completed = 0
    
    with ThreadPoolExecutor(max_workers=8) as executor:
        # Submit all the tasks
        future_to_pdf = {
            executor.submit(analyze_pdf, pdf, binary_path): pdf 
            for pdf in pdf_files
        }
        
        # Process results as they complete
        for future in as_completed(future_to_pdf):
            completed += 1
            pdf = future_to_pdf[future]
            
            try:
                result = future.result()
                results.append(result)
                
                # Show progress every 50 PDFs or at milestones
                if completed % 50 == 0 or completed in [1, 10, 25] or completed == total_pdfs:
                    progress_pct = (completed / total_pdfs) * 100
                    elapsed = time.time() - start_time
                    rate = completed / elapsed if elapsed > 0 else 0
                    eta = (total_pdfs - completed) / rate if rate > 0 else 0
                    print(f"Progress: {completed}/{total_pdfs} ({progress_pct:.1f}%) - "
                          f"Rate: {rate:.1f} PDFs/s - ETA: {eta:.1f}s")
                    
            except Exception as exc:
                print(f"Error processing {pdf}: {exc}")
    
    total_time = time.time() - start_time
    
    # Analyze the results
    success_count = sum(1 for r in results if r['status'] == 'success')
    error_count = sum(1 for r in results if r['status'] == 'error')
    timeout_count = sum(1 for r in results if r['status'] == 'timeout')
    exception_count = sum(1 for r in results if r['status'] == 'exception')
    
    # Group errors by type
    error_types = defaultdict(int)
    for r in results:
        if r['error_type']:
            error_types[r['error_type']] += 1
    
    # Generate the report
    print(f"\n\nComplete PDF Analysis - oxidize-pdf")
    print("=" * 40)
    print(f"Total PDFs analyzed: {total_pdfs}")
    print(f"Successful: {success_count} ({success_count/total_pdfs*100:.1f}%)")
    print(f"Errors: {error_count} ({error_count/total_pdfs*100:.1f}%)")
    print(f"Timeouts: {timeout_count}")
    print(f"Exceptions: {exception_count}")
    print(f"Total time: {total_time:.1f}s")
    print(f"Average rate: {total_pdfs/total_time:.1f} PDFs/s")
    
    if error_types:
        print(f"\nError Breakdown:")
        for error_type, count in sorted(error_types.items(), key=lambda x: x[1], reverse=True):
            pct = (count / total_pdfs) * 100
            print(f"  {error_type}: {count} ({pct:.1f}%)")
    
    # Comparison with baseline
    baseline_total = 743
    baseline_success = 550
    baseline_pct = (baseline_success / baseline_total) * 100
    current_pct = (success_count / total_pdfs) * 100
    improvement = current_pct - baseline_pct
    
    print(f"\nImprovements since baseline:")
    print(f"  Baseline: {baseline_success}/{baseline_total} ({baseline_pct:.1f}%)")
    print(f"  Current: {success_count}/{total_pdfs} ({current_pct:.1f}%)")
    print(f"  Improvement: {improvement:+.1f}%")
    
    # Next priorities
    print(f"\nNext priorities:")
    priority_errors = sorted(error_types.items(), key=lambda x: x[1], reverse=True)[:3]
    for i, (error_type, count) in enumerate(priority_errors, 1):
        print(f"{i}. {error_type} ({count} cases)")
    
    # Save the detailed results
    timestamp = time.strftime("%Y%m%d_%H%M%S")
    json_filename = f"pdf_analysis_complete_{timestamp}.json"
    
    summary = {
        'timestamp': timestamp,
        'total_pdfs': total_pdfs,
        'successful': success_count,
        'errors': error_count,
        'timeouts': timeout_count,
        'exceptions': exception_count,
        'success_rate': current_pct,
        'total_time': total_time,
        'error_types': dict(error_types),
        'baseline_comparison': {
            'baseline_success_rate': baseline_pct,
            'current_success_rate': current_pct,
            'improvement': improvement
        },
        'results': results
    }
    
    with open(json_filename, 'w') as f:
        json.dump(summary, f, indent=2)
    
    print(f"\nDetailed results saved to: {json_filename}")
    
    # Show a few specific cases if there are notable improvements
    if improvement > 5:  # If the improvement is significant
        print(f"\n✅ Significant improvement! (+{improvement:.1f}%)")
        
        # Show PDFs that now work (just a few examples)
        newly_working = []
        known_problematic = [
            "Course_Glossary_SUPPLY_LIST.pdf",
            "liarsandoutliers_enablingthetrustthatsocietyneedstothrive.pdf",
            "cryptography_engineering_design_principles_and_practical_applications.pdf"
        ]
        
        for result in results:
            if result['status'] == 'success' and result['file'] in known_problematic:
                newly_working.append(result['file'])
        
        if newly_working:
            print(f"\nPreviously problematic PDFs now working:")
            for pdf in newly_working:
                print(f"  ✓ {pdf}")
    
    return 0

if __name__ == "__main__":
    exit_code = main()
    sys.exit(exit_code)
